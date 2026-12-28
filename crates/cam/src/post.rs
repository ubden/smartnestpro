//! Post'lar: takım yolunu bir denetleyicinin diline çeviren küçük JavaScript dosyaları.
//!
//! Betik boş bir ortamda çalışır: dosya, ağ, saat ve modül yükleme yoktur; belleği ve
//! süresi sınırlıdır. Ne yazarsa yazsın çıktısı [`crate::read`] ile yeniden okunur.
use std::{collections::BTreeMap, time::Duration};

use anyhow::{Context as _, anyhow, ensure};
use rquickjs::{CatchResultExt, Context, Function, Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use snp_host::Instant;

use crate::{Depth, Process, Program, Side, Step, Tech};

const PRELUDE: &str = include_str!("../posts/prelude.js");
/// Paketle gelen post'lar.
pub const BUILTIN: [(&str, &str); 4] = [
    ("qtplasmac", include_str!("../posts/qtplasmac.js")),
    ("grbl", include_str!("../posts/grbl.js")),
    ("edge", include_str!("../posts/edge.js")),
    ("iso", include_str!("../posts/iso.js")),
];

const MEMORY: usize = 384 << 20;
const TIME: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub tr: String,
    pub en: String,
    /// Sonradan eklendi; kullanıcının eski post'unda bulunmayabilir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Texts {
    pub tr: Vec<String>,
    pub en: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    Number,
    Switch,
    Text,
    Choice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub label: Text,
}

/// Kullanıcının değiştirebildiği post ayarı.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Property {
    pub id: String,
    pub kind: Control,
    pub default: Value,
    pub label: Text,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    /// Sayının en küçüğü.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Yalnız bu işlemlerde görünür; boşsa hepsinde.
    #[serde(default, rename = "for", skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<Process>,
}

/// Post'un kendini tanıtması.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub processes: Vec<Process>,
    pub extension: String,
    pub units: Vec<Units>,
    #[serde(default)]
    pub limit: usize,
    /// "app", "controller"
    #[serde(default)]
    pub kerf: Vec<String>,
    #[serde(default)]
    pub properties: Vec<Property>,
    #[serde(default)]
    pub notes: Texts,
    #[serde(default)]
    pub sources: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    #[default]
    Mm,
    Inch,
}

/// Kodun denetleyicide yaptığı iş; geri okuma buna göre yorumlar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Cut,
    Mark,
    /// Kesme ve markalama aynı kafadır; ayıran S gücüdür.
    Beam,
    /// Kesen, Z'nin inmesidir.
    Spindle,
    Off,
    /// Hareket sürerken takım geçici kapalı.
    Idle,
    Resume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Centre {
    Incremental,
    Absolute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dwell {
    #[serde(rename = "s")]
    Seconds,
    #[serde(rename = "ms")]
    Millis,
}

/// Takım değişince takımın kaydırması nasıl uygulanır.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Length {
    /// `G43 H` takımın numarasıyla.
    Tool,
    /// `G43 H0`: takılı olanınki.
    Loaded,
}

/// Post'un kullandığı dilin tanımı.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dialect {
    pub allowed: Vec<String>,
    pub effects: BTreeMap<String, Effect>,
    pub centre: Centre,
    pub over: bool,
    pub limit: usize,
    pub dwell: Option<Dwell>,
    /// %100 gücün S karşılığı.
    pub power: Option<f64>,
    /// Frezenin devri.
    #[serde(default)]
    pub rpm: Option<f64>,
    /// Denetleyicinin kerf telafisi: program değerini de yazar (`G43 X`).
    #[serde(default)]
    pub kerf: bool,
    /// Kerf telafisinin yazılan numarası (`D`).
    #[serde(default)]
    pub offset: Option<f64>,
    #[serde(default)]
    pub length: Option<Length>,
    pub end: String,
}

/// Post'a verilen iş. `program` yazılacak hâliyledir: sıfırı taşınmış, kerf kipi uygulanmış.
pub struct Job<'a> {
    pub program: &'a Program,
    pub tech: &'a Tech,
    pub depth: &'a Depth,
    pub units: Units,
    pub controller: bool,
    /// Program numarası.
    pub number: u32,
    /// Kodun başına açıklama olarak yazılan satırlar.
    pub notes: Vec<String>,
    pub props: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Written {
    pub code: String,
    pub dialect: Dialect,
}

pub struct Post {
    pub meta: Meta,
    context: Context,
    /// Bağlam bunun içinde yaşar.
    runtime: Runtime,
}

impl Post {
    pub fn load(source: &str) -> anyhow::Result<Self> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(1 << 20);
        let context = Context::full(&runtime)?;
        let mut post = Self { meta: blank(), context, runtime };
        let text = post.guarded(|ctx| {
            ctx.eval::<(), _>(PRELUDE).catch(&ctx).map_err(|e| anyhow!("{e}"))?;
            ctx.eval::<(), _>(source).catch(&ctx).map_err(|e| anyhow!("{e}"))?;
            ctx.eval::<String, _>("meta()").catch(&ctx).map_err(|e| anyhow!("{e}"))
        })?;
        post.meta = serde_json::from_str(&text).context("post tanımı")?;
        let m = &post.meta;
        ensure!(!m.id.is_empty() && !m.processes.is_empty() && !m.units.is_empty(), "post tanımı eksik: id, processes, units");
        let plain = |s: &str| s.len() < 9 && s.chars().all(|c| c.is_ascii_alphanumeric());
        ensure!(!m.extension.is_empty() && plain(&m.extension), "post uzantısı geçersiz");
        Ok(post)
    }

    /// Süre sınırıyla çalıştırır.
    fn guarded<T>(&self, run: impl FnOnce(rquickjs::Ctx) -> anyhow::Result<T>) -> anyhow::Result<T> {
        let end = Instant::now() + TIME;
        self.runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > end)));
        let out = self.context.with(run);
        self.runtime.set_interrupt_handler(None);
        out
    }

    pub fn write(&self, job: &Job) -> anyhow::Result<Written> {
        self.run(input(&self.meta, job)?)
    }

    /// `text`: [`input`] çıktısı.
    pub fn run(&self, text: String) -> anyhow::Result<Written> {
        let made = self.guarded(|ctx| {
            let run: Function = ctx.globals().get("run")?;
            run.call::<_, String>((text,)).catch(&ctx).map_err(|e| anyhow!("{e}"))
        })?;
        serde_json::from_str(&made).context("post çıktısı")
    }
}

impl Meta {
    /// Kullanıcının verdiği ayarlar; eksik, türü yanlış veya sınırın altındaki varsayılana döner.
    pub fn props(&self, given: &Map<String, Value>) -> Map<String, Value> {
        let fits = |p: &Property, v: &Value| match p.kind {
            Control::Number => v.as_f64().is_some_and(|v| v.is_finite() && p.min.is_none_or(|m| v >= m)),
            Control::Switch => v.is_boolean(),
            Control::Text => v.as_str().is_some_and(|s| s.len() < 200),
            Control::Choice => p.options.iter().any(|o| v.as_str() == Some(&o.id)),
        };
        self.properties.iter().map(|p| (p.id.clone(), given.get(&p.id).filter(|v| fits(p, v)).unwrap_or(&p.default).clone())).collect()
    }
}

/// Betiğe verilen iş (JSON).
pub fn input(meta: &Meta, job: &Job) -> anyhow::Result<String> {
    #[derive(Serialize)]
    struct Out<'a> {
        steps: &'a [Step],
        size: [f64; 2],
        tech: &'a Tech,
        depth: &'a Depth,
        units: Units,
        controller: bool,
        number: u32,
        notes: &'a [String],
        props: Map<String, Value>,
    }
    Ok(serde_json::to_string(&Out {
        steps: &job.program.steps,
        size: job.program.size,
        tech: job.tech,
        depth: job.depth,
        units: job.units,
        controller: job.controller && job.program.steps.iter().any(|s| s.side != Side::None),
        number: job.number,
        notes: &job.notes,
        props: meta.props(&job.props),
    })?)
}

fn blank() -> Meta {
    Meta {
        id: String::new(),
        name: String::new(),
        version: String::new(),
        processes: vec![],
        extension: String::new(),
        units: vec![],
        limit: 0,
        kerf: vec![],
        properties: vec![],
        notes: Texts::default(),
        sources: vec![],
    }
}
