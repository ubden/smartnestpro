//! Senaryolar, adlandırılmış sürümler, kütüphane ve siparişten projeye parça alma.
use std::{collections::BTreeSet, sync::Arc};

use anyhow::{Result, ensure};
use serde_json::{Value, json};

use crate::{
    App, arg, check_nest, check_plates, lock,
    messages::{Code, fail},
    project::{File, Nest, Part, Plate, Project, Scenario, Tag, Version, key},
    search::stats,
    settings::Settings,
    shop::{self, Item, Latest, LayerRule, Line, Order},
};

/// Kütüphanedeki parçayı projeye ekler ya da projede varsa günceller; parçanın numarası döner.
fn bring(p: &mut Project, l: &Latest, quantity: u32, tag: Tag) -> Result<u32> {
    let shape = key(&serde_json::to_vec(&l.shape)?);
    let same = |x: &Part| x.tag.item == Some(l.item.id) && x.tag.line == tag.line;
    p.shapes.entry(shape.clone()).or_insert_with(|| Arc::new(l.shape.clone()));
    if let Some(i) = p.parts.iter().position(same) {
        let x = &mut p.parts[i];
        (x.quantity, x.shape, x.tag) = (quantity, shape, tag);
        let (id, file) = (x.id, x.file);
        let data = key(&l.data);
        p.data.insert(data.clone(), Arc::new(l.data.clone()));
        p.files.iter_mut().filter(|f| f.id == file).for_each(|f| *f = File { id: file, data: data.clone(), confirmed: true, ..l.file.clone() });
        return Ok(id);
    }
    let file = p.id();
    let data = key(&l.data);
    p.data.insert(data.clone(), Arc::new(l.data.clone()));
    p.files.push(File { id: file, data, confirmed: true, ..l.file.clone() });
    let id = p.id();
    p.parts.push(Part {
        id,
        file,
        name: l.item.name.clone(),
        quantity,
        shape,
        rule: None,
        priority: 0,
        filler: false,
        most: false,
        nth: l.file.only,
        tag,
        finish: Default::default(),
        raw: None,
    });
    Ok(id)
}

fn tag_of(l: &Latest) -> Tag {
    Tag { code: l.item.code.clone(), revision: l.item.revision.clone(), next_op: l.item.next_op.clone(), item: Some(l.item.id), ..Default::default() }
}

/// Projenin malzemesi boşsa parçanınkini alır; doluysa uyuyor mu diye bakar.
fn suits(p: &mut Project, i: &Item, settings: &Settings) -> bool {
    if i.material.is_empty() && i.thickness == 0.0 {
        return true;
    }
    if p.material.is_empty() && p.thickness == 0.0 && p.parts.is_empty() {
        p.material.clone_from(&i.material);
        p.grade.clone_from(&i.grade);
        p.thickness = i.thickness;
        p.density = density(settings, &i.material);
        return true;
    }
    p.material.to_lowercase() == i.material.to_lowercase() && (p.thickness - i.thickness).abs() < 0.01
}

pub fn density(s: &Settings, material: &str) -> f64 {
    s.materials.iter().find(|m| m.name.to_lowercase() == material.trim().to_lowercase()).map_or(0.0, |m| m.density)
}

impl App {
    /// Projedeki parçaları kütüphaneye yazar; şekli değişen parça yeni revizyon olur.
    fn keep_items(&self, ids: &[u32]) -> Result<Vec<(u32, i64, String)>> {
        let p = self.state().project.clone();
        let guard = lock(&self.0.db);
        let tx = guard.sql().unchecked_transaction()?;
        let mut out = vec![];
        for x in p.parts.iter().filter(|x| ids.contains(&x.id)) {
            let f = p.file(x.file)?;
            let nth = f.only.or(x.nth).unwrap_or_else(|| p.parts.iter().filter(|y| y.file == x.file).position(|y| y.id == x.id).unwrap_or(0));
            let file = File { only: Some(nth), ..f.clone() };
            let shape = p.shape(&x.shape)?;
            let data = p.data.get(&f.data).ok_or_else(|| fail(Code::NotFound, &[]))?;
            let old = x.tag.item.and_then(|id| shop::latest(guard.sql(), id).ok()).map(|l| l.item);
            let mut item = Item {
                id: old.as_ref().map_or(0, |i| i.id),
                code: x.tag.code.clone(),
                name: x.name.clone(),
                customer: p.customer.or(old.as_ref().and_then(|i| i.customer)),
                material: p.material.clone(),
                grade: p.grade.clone(),
                thickness: p.thickness,
                next_op: x.tag.next_op.clone(),
                note: x.tag.note.clone(),
                revision: x.tag.revision.clone(),
                ..old.unwrap_or_default()
            };
            let (id, revision) = shop::put_item(guard.sql(), &mut item, &file, &x.shape, shape, data)?;
            out.push((x.id, id, revision));
        }
        tx.commit()?;
        drop(guard);
        self.edit(false, |p| {
            for (part, item, revision) in &out {
                for x in p.parts.iter_mut().filter(|x| x.id == *part) {
                    x.tag.item = Some(*item);
                    x.tag.revision.clone_from(revision);
                }
            }
            Ok(())
        })?;
        Ok(out)
    }

    /// Dosyanın katman seçimlerini projenin müşterisine öğretir.
    pub(crate) fn learn_layers(&self, file: u32) -> Result<()> {
        let rules = {
            let s = self.state();
            let Some(customer) = s.project.customer else { return Ok(()) };
            let f = s.project.file(file)?;
            let rules: Vec<_> =
                f.styles.iter().zip(&f.settings.ops).map(|(s, op)| LayerRule { layer: s.layer.clone(), color: s.color.clone(), op: *op }).collect();
            (customer, rules)
        };
        shop::learn(lock(&self.0.db).sql(), rules.0, rules.1)
    }

    /// Müşterinin bilinen katmanları dosyanın önerilen işlemlerini değiştiriyorsa yeni ayar.
    pub(crate) fn habit(&self, styles: &[snp_import::Style], settings: &snp_import::Settings) -> Option<snp_import::Settings> {
        let customer = self.state().project.customer?;
        let profile = shop::customer(lock(&self.0.db).sql(), customer).ok()??.profile;
        let mut out = settings.clone();
        for (s, op) in styles.iter().zip(&mut out.ops) {
            if let Some(r) = profile.iter().find(|r| r.layer == s.layer && r.color == s.color) {
                *op = r.op;
            }
        }
        (out.ops != settings.ops).then_some(out)
    }

    pub(crate) fn plan(&self, name: &str, a: &Value) -> Result<Option<Value>> {
        let settings = || lock(&self.0.db).get::<Settings>("settings");
        match name {
            "scenario.add" => {
                let title: String = arg(a, "name")?;
                let nest = a.get("nest").map(|_| arg::<Nest>(a, "nest")).transpose()?;
                let plates = a.get("plates").map(|_| arg::<Vec<Plate>>(a, "plates")).transpose()?;
                nest.iter().try_for_each(check_nest)?;
                check_plates(plates.as_deref().unwrap_or(&[]))?;
                // Şimdiki sonuç aynı ayarla bulunduysa yeniden aranmaz.
                let current = nest.is_none() && plates.is_none();
                let settings = settings();
                self.edit(true, |p| {
                    let result = p.result.clone().filter(|_| current && !p.stale());
                    let stats = result.as_ref().map(|r| stats(p, r, &settings)).transpose()?;
                    let result = result.map(std::sync::Arc::new);
                    let mut plates = plates.unwrap_or_else(|| p.plates.clone());
                    plates.iter_mut().filter(|x| x.id == 0).for_each(|x| x.id = p.id());
                    let nest = nest.unwrap_or_else(|| p.nest.clone());
                    let id = p.id();
                    p.scenarios.push(Scenario { id, name: title.trim().chars().take(80).collect(), nest, plates, result, stats });
                    Ok(())
                })?;
            }
            "scenario.remove" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                self.edit(true, |p| {
                    p.scenarios.retain(|s| !ids.contains(&s.id));
                    Ok(())
                })?;
            }
            "scenario.run" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                self.start_scenarios(&ids, arg::<Option<f64>>(a, "seconds")?.unwrap_or(10.0))?;
            }
            "scenario.apply" => {
                let id: u32 = arg(a, "id")?;
                self.detach();
                self.edit(true, |p| {
                    let s = p.scenarios.iter().find(|s| s.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?.clone();
                    (p.nest, p.plates, p.result) = (s.nest, s.plates, s.result.map(|r| (*r).clone()));
                    Ok(())
                })?;
            }
            "version.save" => {
                let mut title: String = arg::<String>(a, "name")?.trim().chars().take(80).collect();
                let date = shop::now(lock(&self.0.db).sql())?;
                if title.is_empty() {
                    title.clone_from(&date);
                }
                self.edit(false, |p| {
                    let mut own = p.clone();
                    own.versions.clear();
                    own.shapes.clear();
                    own.data.clear();
                    let id = p.id();
                    p.versions.push(Version { id, name: title, date, project: Arc::new(own) });
                    Ok(())
                })?;
            }
            "version.restore" => {
                let id: u32 = arg(a, "id")?;
                self.detach();
                self.edit(true, |p| {
                    let old = p.versions.iter().find(|v| v.id == id).ok_or_else(|| fail(Code::NotFound, &[]))?.project.clone();
                    // Yayımlanmış plakalar atölyededir; sürüme dönmek onları geri getirmez.
                    *p = Project {
                        versions: std::mem::take(&mut p.versions),
                        released: std::mem::take(&mut p.released),
                        shapes: std::mem::take(&mut p.shapes),
                        data: std::mem::take(&mut p.data),
                        uid: p.uid.clone(),
                        next: p.next,
                        ..(*old).clone()
                    };
                    Ok(())
                })?;
            }
            "version.remove" => {
                let id: u32 = arg(a, "id")?;
                self.edit(false, |p| {
                    p.versions.retain(|v| v.id != id);
                    Ok(())
                })?;
            }
            "plates.stock" => {
                let ids: Vec<i64> = arg(a, "ids")?;
                let replace = a.get("replace").and_then(Value::as_bool).unwrap_or(false);
                let stocks = shop::stocks(lock(&self.0.db).sql())?;
                self.edit(true, |p| {
                    if replace {
                        p.plates.clear();
                    }
                    for s in stocks.iter().filter(|s| ids.contains(&s.id)) {
                        if p.plates.iter().any(|x| x.stock == Some(s.id)) {
                            continue;
                        }
                        let id = p.id();
                        p.plates.push(Plate {
                            id,
                            name: s.name.clone(),
                            width: s.width,
                            height: s.height,
                            count: Some(s.free()),
                            stock: Some(s.id),
                            remnant: s.remnant,
                            code: s.code.clone(),
                            heat: s.heat.clone(),
                            cost: s.cost,
                            margins: [0.0; 4],
                            outline: s.outline.clone(),
                            defects: s.defects.clone(),
                            ..Default::default()
                        });
                        if p.material.is_empty() {
                            p.material.clone_from(&s.material);
                            p.grade.clone_from(&s.grade);
                            p.thickness = s.thickness;
                        }
                    }
                    Ok(())
                })?;
                let s = settings();
                self.edit(false, |p| {
                    if p.density == 0.0 {
                        p.density = density(&s, &p.material);
                    }
                    Ok(())
                })?;
            }
            "item.keep" => {
                let kept = self.keep_items(&arg::<Vec<u32>>(a, "parts")?)?;
                return Ok(Some(json!({ "kept": kept.len(), "view": self.view() })));
            }
            // Kütüphaneden parça ekler veya projedeki eski revizyonu yeniler.
            "item.add" => {
                let items: Vec<(i64, u32)> = arg(a, "items")?;
                let found = {
                    let db = lock(&self.0.db);
                    items.iter().map(|(id, n)| Ok((shop::latest(db.sql(), *id)?, *n))).collect::<Result<Vec<_>>>()?
                };
                let s = settings();
                let other = self.edit(true, |p| {
                    let mut other = vec![];
                    for (l, n) in &found {
                        // Projede varsa adedi artar.
                        let have = p.parts.iter().find(|x| x.tag.item == Some(l.item.id) && x.tag.line.is_none()).map_or(0, |x| x.quantity);
                        if suits(p, &l.item, &s) {
                            bring(p, l, (have + (*n).max(1)).min(10_000), tag_of(l))?;
                        } else {
                            other.push(l.item.name.clone());
                        }
                    }
                    Ok(other)
                })?;
                return Ok(Some(json!({ "other": other, "view": self.view() })));
            }
            "item.refresh" => {
                let ids: Vec<u32> = arg(a, "parts")?;
                let parts: Vec<Part> = self.state().project.parts.iter().filter(|x| ids.contains(&x.id) && x.tag.item.is_some()).cloned().collect();
                let found = {
                    let db = lock(&self.0.db);
                    parts.iter().filter_map(|x| Some((x.clone(), shop::latest(db.sql(), x.tag.item?).ok()?))).collect::<Vec<_>>()
                };
                self.edit(true, |p| {
                    for (x, l) in &found {
                        bring(p, l, x.quantity, Tag { revision: l.item.revision.clone(), ..x.tag.clone() })?;
                    }
                    Ok(())
                })?;
            }
            // Siparişlerin kalan adetlerini projeye alır.
            "order.nest" => {
                let ids: Vec<i64> = arg(a, "orders")?;
                let (rows, uid) = (shop::orders(lock(&self.0.db).sql())?, self.state().project.uid.clone());
                let mut found: Vec<(Order, Line, Option<Latest>)> = vec![];
                let mut names = vec![];
                {
                    let db = lock(&self.0.db);
                    let customers = shop::customers(db.sql())?;
                    for o in rows.into_iter().filter(|o| ids.contains(&o.id)) {
                        names.push((o.id, o.customer.and_then(|c| customers.iter().find(|x| x.id == c)).map(|c| c.name.clone()).unwrap_or_default()));
                        for l in o.lines.clone() {
                            let item = l.item.and_then(|id| shop::latest(db.sql(), id).ok());
                            found.push((o.clone(), l, item));
                        }
                    }
                }
                let s = settings();
                let mut missing = vec![];
                let mut other: BTreeSet<String> = BTreeSet::new();
                let mut added = 0;
                self.edit(true, |p| {
                    if p.uid.is_empty() {
                        p.uid = uid.clone();
                    }
                    for (o, l, item) in &found {
                        // Bu projede yayımlananlar projenin kendi kalanından düşülür.
                        let own: u32 = p.parts.iter().filter(|x| x.tag.line == Some(l.id)).map(|x| p.released(x.id)).sum();
                        let left = l.quantity.saturating_sub((l.cut + l.released).saturating_sub(own));
                        let Some(item) = item else {
                            missing.push(l.name.clone());
                            continue;
                        };
                        if left == 0 {
                            continue;
                        }
                        if !suits(p, &item.item, &s) {
                            other.insert(format!("{} ({} {} mm)", l.name, item.item.material, item.item.thickness));
                            continue;
                        }
                        let customer = names.iter().find(|n| n.0 == o.id).map(|n| n.1.clone()).unwrap_or_default();
                        let tag = Tag { order: o.number.clone(), due: o.due.clone(), customer, line: Some(l.id), note: l.note.clone(), ..tag_of(item) };
                        bring(p, item, left.min(10_000), tag)?;
                        added += 1;
                    }
                    if p.name.is_empty() {
                        p.name = found.first().map_or_else(String::new, |f| f.0.number.clone());
                    }
                    if p.customer.is_none() && names.len() == 1 {
                        p.customer = found.first().and_then(|f| f.0.customer);
                    }
                    Ok(())
                })?;
                return Ok(Some(json!({ "added": added, "missing": missing, "other": other, "view": self.view() })));
            }
            // Projedeki parçalardan sipariş açar: önce kütüphaneye, sonra siparişe.
            "order.make" => {
                let mut o: Order = arg(a, "order")?;
                let ids: Vec<u32> = arg(a, "parts")?;
                ensure!(!ids.is_empty(), fail(Code::NoParts, &[]));
                let kept = self.keep_items(&ids)?;
                let parts = self.state().project.parts.clone();
                let of = |part: u32| parts.iter().find(|x| x.id == part);
                o.lines = kept
                    .iter()
                    .filter_map(|(part, item, _)| {
                        let x = of(*part)?;
                        Some(Line {
                            item: Some(*item),
                            code: x.tag.code.clone(),
                            name: x.name.clone(),
                            quantity: x.quantity.max(1),
                            note: x.tag.note.clone(),
                            ..Default::default()
                        })
                    })
                    .collect();
                let customer = {
                    let db = lock(&self.0.db);
                    let tx = db.sql().unchecked_transaction()?;
                    shop::put_order(db.sql(), &mut o)?;
                    tx.commit()?;
                    o.customer.and_then(|c| shop::customer(db.sql(), c).ok().flatten()).map(|c| c.name).unwrap_or_default()
                };
                self.edit(true, |p| {
                    for ((part, ..), l) in kept.iter().zip(&o.lines) {
                        for x in p.parts.iter_mut().filter(|x| x.id == *part) {
                            x.tag.order.clone_from(&o.number);
                            x.tag.due.clone_from(&o.due);
                            if !customer.is_empty() {
                                x.tag.customer.clone_from(&customer);
                            }
                            x.tag.line = Some(l.id);
                        }
                    }
                    p.customer = o.customer.or(p.customer);
                    Ok(())
                })?;
                return Ok(Some(json!({ "number": o.number, "view": self.view() })));
            }
            _ => return Err(anyhow::anyhow!("bilinmeyen komut: {name}")),
        }
        Ok(None)
    }

    /// Siparişte sonradan değişen müşteri, termin ve numara açık projedeki parçalara da yazılır.
    pub(crate) fn follow_order(&self, id: i64) -> Result<()> {
        let (order, customer) = {
            let db = lock(&self.0.db);
            let Some(o) = shop::orders(db.sql())?.into_iter().find(|o| o.id == id) else { return Ok(()) };
            let customer = o.customer.and_then(|c| shop::customer(db.sql(), c).ok().flatten()).map(|c| c.name).unwrap_or_default();
            (o, customer)
        };
        let new = |tag: &Tag| -> Option<Tag> {
            order.lines.iter().any(|l| Some(l.id) == tag.line).then(|| Tag {
                order: order.number.clone(),
                due: order.due.clone(),
                customer: if customer.is_empty() { tag.customer.clone() } else { customer.clone() },
                ..tag.clone()
            })
        };
        if !self.state().project.parts.iter().any(|p| new(&p.tag).is_some_and(|t| t != p.tag)) {
            return Ok(());
        }
        self.edit(false, |p| {
            for x in &mut p.parts {
                if let Some(tag) = new(&x.tag) {
                    x.tag = tag;
                }
            }
            p.customer = p.customer.or(order.customer);
            Ok(())
        })
    }
}
