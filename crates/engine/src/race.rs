//! İşe uygun motorları aynı anda, ayrı süreçlerde çalıştırır ve geçerli en iyi sonucu verir.
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use serde::Serialize;
use snp_host::{
    Instant, WEB,
    run::{Child, Line, start},
};

use crate::{
    Dunnock, Job, Layout, Metrics, Proof, SolveOptions, Terms, better, check, packing,
    worker::{EngineKind, Message, Request},
};

#[derive(Clone, Debug, Serialize)]
pub struct Best {
    pub engine: EngineKind,
    /// Aramanın başından beri geçen süre.
    pub seconds: f64,
    pub layout: Layout,
    pub metrics: Metrics,
}

/// Yanımızda gelen ek çözücüler; bulunmayan kullanılmaz.
#[derive(Clone, Debug, Default)]
pub struct Tools {
    /// Dunnock kitaplığı.
    pub dunnock: Option<PathBuf>,
    /// PackingSolver'ın giyotin programı.
    pub saw: Option<PathBuf>,
}

impl Tools {
    /// Klasörde bulunanlar.
    pub fn beside(dir: &Path) -> Self {
        let find = |name: String| Some(dir.join(name)).filter(|p| p.is_file());
        Self { dunnock: find(format!("dunnock{}", std::env::consts::DLL_SUFFIX)), saw: find(format!("snp-saw{}", std::env::consts::EXE_SUFFIX)) }
    }

    /// Geliştirme ve testler için depodaki `vendor/<motor>/<sistem>` klasörleri.
    pub fn vendor() -> Self {
        let system = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", _) => "macos".into(), // iki işlemci için tek dosya
            (os, "x86_64") => format!("{os}-x64"),
            (os, "aarch64") => format!("{os}-arm64"),
            (os, arch) => format!("{os}-{arch}"),
        };
        let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor");
        let of = |name: &str| vendor.join(name).join(&system).canonicalize().map(|d| Self::beside(&d)).unwrap_or_default();
        Self { dunnock: of("dunnock").dunnock, saw: of("packingsolver").saw }
    }
}

enum Event {
    Proof(Proof),
    Found(EngineKind, Layout),
    End(EngineKind, Option<String>),
}

fn tools_many(second: &Option<(EngineKind, Option<PathBuf>)>) -> bool {
    second.as_ref().is_some_and(|s| s.0 == EngineKind::PackingSolver)
}

pub struct Race {
    children: Vec<Child>,
    events: Receiver<Event>,
    running: usize,
    job: Job,
    terms: Terms,
    options: SolveOptions,
    start: Instant,
    pub best: Option<Best>,
    /// Çubuk işinde alt sınır; sonuçla eşitse daha iyisi yoktur.
    pub proof: Option<Proof>,
    /// Motorların hata iletileri; bir motorun hatası diğerini durdurmaz.
    pub errors: Vec<(EngineKind, String)>,
}

impl Race {
    pub fn start(exe: &Path, tools: Tools, job: Job, terms: Terms, options: SolveOptions) -> Result<Self> {
        let (tx, events) = channel();
        let mut race = Self { children: vec![], events, running: 0, start: Instant::now(), best: None, proof: None, errors: vec![], job, terms, options };
        let (job, terms) = (&race.job, &race.terms);
        // İlk sıradaki her işi çözer; ikincisi ancak iş ona uygunsa katılır.
        let (first, second) = if terms.bar {
            (EngineKind::Bar, None)
        } else if terms.saw.is_some() {
            (EngineKind::Guillotine, tools.saw.filter(|_| packing::supports(job, terms)).map(|p| (EngineKind::PackingSolver, Some(p))))
        } else if !terms.weaves.is_empty() {
            (EngineKind::Cloth, None)
        } else if !terms.zones.is_empty() {
            (EngineKind::Nestbolt, terms.open.is_empty().then_some((EngineKind::Cloth, None)))
        } else {
            let plain = terms.open.is_empty() && terms.weights.is_empty() && Dunnock::supports(job);
            (EngineKind::Nestbolt, tools.dunnock.filter(|_| plain).map(|p| (EngineKind::Dunnock, Some(p))))
        };
        let cores = snp_host::cores();
        // PackingSolver kendi iş parçacıklarını açar; yanındaki aramamıza bir tane yeter.
        let threads = if tools_many(&second) { 1 } else { cores.saturating_sub(usize::from(second.is_some())).max(1) };
        race.spawn(exe, first, None, threads, &tx)?;
        if let Some((engine, path)) = second
            && let Err(e) = race.spawn(exe, engine, path, 1, &tx)
        {
            race.errors.push((engine, format!("{e:#}")));
        }
        Ok(race)
    }

    fn spawn(&mut self, exe: &Path, engine: EngineKind, library: Option<PathBuf>, threads: usize, tx: &Sender<Event>) -> Result<()> {
        let request = serde_json::to_string(&Request { engine, job: self.job.clone(), terms: self.terms.clone(), options: self.options, library })?;
        let tx = tx.clone();
        // İşin nasıl bittiği; motor bir şey demeden kapandıysa bu ileti kalır.
        let end = RefCell::new(Some("motor beklenmedik biçimde kapandı".to_owned()));
        let child = start(exe, "solve", threads, request, move |line| {
            let Line::Text(line) = line else {
                return drop(tx.send(Event::End(engine, end.take())));
            };
            match serde_json::from_str(&line) {
                Ok(Message::Found { layout }) => drop(tx.send(Event::Found(engine, layout))),
                Ok(Message::Proof { proof }) => drop(tx.send(Event::Proof(proof))),
                Ok(Message::Done) => drop(end.take()),
                Ok(Message::Failed { message }) => drop(end.replace(Some(message))),
                Err(_) => {}
            }
        })
        .context("çözüm süreci başlatılamadı")?;
        self.children.push(child);
        self.running += 1;
        Ok(())
    }

    pub fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Tarayıcıda beklenmez: satırlar, denetim sayfaya dönünce gelir.
    fn next(&self, until: Instant) -> Result<Event, RecvTimeoutError> {
        if WEB {
            return self.events.try_recv().map_err(|e| if e == TryRecvError::Empty { RecvTimeoutError::Timeout } else { RecvTimeoutError::Disconnected });
        }
        self.events.recv_timeout(until.saturating_duration_since(Instant::now()))
    }

    /// Yeni bir en iyi bulununca veya `wait` dolunca döner. `false`: arama bitti.
    pub fn step(&mut self, wait: Duration) -> bool {
        let until = Instant::now() + wait;
        while self.running > 0 {
            // Tekrarlanabilir aramada süre değil iş miktarı sınırdır.
            // Hiç sonuç yokken süre bitmiş sayılmaz: yüklü bilgisayarda ilk yerleşim gecikebilir.
            // Aşamalı işte yarım yerleşim de öyledir; arama işini bitirince kendisi haber verir.
            let whole = self.best.as_ref().is_some_and(|b| !self.terms.staged() || b.metrics.placed_parts == b.metrics.requested_parts);
            let extra = if !whole {
                self.options.seconds.max(20.0)
            } else if self.terms.staged() {
                3.0
            } else {
                0.5
            };
            if !self.options.repeatable && self.elapsed() > self.options.seconds + extra {
                self.stop();
                break;
            }
            match self.next(until) {
                Ok(Event::Found(engine, layout)) => {
                    let metrics = match check(&self.job, &self.terms, &layout) {
                        Ok(m) => m,
                        Err(e) => {
                            self.errors.push((engine, format!("denetimden geçmeyen bir yerleşim atıldı: {e:#}")));
                            continue;
                        }
                    };
                    if self.best.as_ref().is_none_or(|b| better(&metrics, &b.metrics)) {
                        // Düşük öncelik ilk sonuçtan sonra başlar: bilgisayar meşgulken düşük öncelikli
                        // süreç hiç sıra alamayabilir ve kullanıcı boş ekrana bakar. Aşamalı işte ilk sonuç
                        // yarımdır; orada bütün parçalar yerleşene kadar beklenir. İlk sıradaki Nestbolt'tur.
                        let whole = |m: &Metrics| !self.terms.staged() || m.placed_parts == m.requested_parts;
                        if whole(&metrics)
                            && self.best.as_ref().is_none_or(|b| !whole(&b.metrics))
                            && !self.terms.bar
                            && self.terms.saw.is_none()
                            && let Some(c) = self.children.first()
                        {
                            c.process().into_iter().for_each(snp_dunnock::lower_priority);
                        }
                        self.best = Some(Best { engine, seconds: self.elapsed(), layout, metrics });
                        return true;
                    }
                }
                Ok(Event::Proof(proof)) => self.proof = Some(proof),
                Ok(Event::End(engine, error)) => {
                    self.running -= 1;
                    self.errors.extend(error.map(|e| (engine, e)));
                }
                Err(RecvTimeoutError::Timeout) => return true,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        false
    }

    /// Süreçleri hemen kapatır; son iyi sonuç kalır.
    pub fn stop(&mut self) {
        let mut children = std::mem::take(&mut self.children);
        children.iter_mut().for_each(Child::kill);
        self.running = 0;
        // Meşgul bilgisayarda düşük öncelikli sürecin kapanması saniyeler sürebilir; kullanıcı beklemez.
        if !children.is_empty() && !WEB {
            std::thread::spawn(move || children.iter_mut().for_each(Child::wait));
        }
    }

    /// Sonuna kadar bekler (komut satırı ve testler).
    pub fn finish(mut self) -> Result<Best> {
        while self.step(Duration::from_millis(200)) {}
        match self.best.take() {
            Some(b) => Ok(b),
            None => bail!("yerleşim bulunamadı: {}", self.errors.iter().map(|e| e.1.as_str()).collect::<Vec<_>>().join("; ")),
        }
    }
}

impl Drop for Race {
    fn drop(&mut self) {
        self.stop();
    }
}
