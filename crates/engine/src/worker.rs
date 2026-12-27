//! Çözüm süreci. Uygulama kendini `--worker solve` ile yeniden başlatır; iş standart
//! girdiden tek satır JSON olarak gelir, sonuçlar standart çıktıya satır satır yazılır.
use std::{
    io::{BufRead, Write},
    path::PathBuf,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{Dunnock, Job, Layout, Nestbolt, Proof, SolveOptions, Terms, bar, cloth, packing, repeat, saw, stage, turn};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    Nestbolt,
    Dunnock,
    /// Kendi giyotin aramamız.
    Guillotine,
    PackingSolver,
    /// Çubuk kesimi.
    Bar,
    /// Desenli kumaş ve bölgeli deri.
    Cloth,
}

#[derive(Serialize, Deserialize)]
pub struct Request {
    pub engine: EngineKind,
    pub job: Job,
    #[serde(default)]
    pub terms: Terms,
    pub options: SolveOptions,
    /// Dunnock kitaplığının veya PackingSolver programının tam yolu.
    pub library: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Message {
    Found {
        layout: Layout,
    },
    /// Çubuk işinde sonucun en iyi olduğu kanıtlandı mı?
    Proof {
        proof: Proof,
    },
    Done,
    Failed {
        message: String,
    },
}

/// Ana süreç ölürse girdi kapanır; sahipsiz çözüm işlemciyi tutmasın.
pub fn exit_with_parent() {
    std::thread::spawn(|| {
        let mut rest = String::new();
        while matches!(std::io::stdin().lock().read_line(&mut rest), Ok(n) if n > 0) {
            rest.clear();
        }
        std::process::exit(0);
    });
}

pub fn send(message: &impl Serialize) {
    let mut out = std::io::stdout().lock();
    let sent = serde_json::to_writer(&mut out, message).is_ok() && out.write_all(b"\n").and_then(|()| out.flush()).is_ok();
    if !sent {
        std::process::exit(0);
    }
}

pub fn solve() {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok();
    exit_with_parent();
    answer(&line, &|m| send(&m));
}

/// İsteği çözer; bulunan her yerleşimi, sonra işin nasıl bittiğini `send` ile bildirir.
pub fn answer(line: &str, send: &dyn Fn(Message)) {
    let run = || -> Result<()> {
        let request: Request = serde_json::from_str(line).context("çözüm isteği okunamadı")?;
        let mut found = |layout| send(Message::Found { layout });
        let Request { engine, job, terms, options, library } = request;
        let dunnock = match engine {
            EngineKind::Dunnock => Some(Dunnock::load(library.as_deref().context("Dunnock kitaplığı yok")?)?),
            _ => None,
        };
        let mut plain = |job: &Job, terms: &Terms, options, found: &mut dyn FnMut(Layout)| match engine {
            EngineKind::Nestbolt => stage::solve(&Nestbolt, job, terms, options, found),
            EngineKind::Dunnock => stage::solve(dunnock.as_ref().context("Dunnock kitaplığı yok")?, job, terms, options, found),
            EngineKind::Guillotine => saw::solve(job, terms, options, found),
            EngineKind::PackingSolver => packing::solve(library.as_deref().context("PackingSolver yok")?, job, terms, options, found),
            EngineKind::Bar => bar::solve(job, terms, options, found, &mut |proof| send(Message::Proof { proof })),
            EngineKind::Cloth => cloth::solve(job, terms, options, found),
        };
        // Topu kendi aramamız olduğu gibi çözer; ötekiler için iş çeyrek tur çevrilir.
        let mut run = |job: &Job, terms: &Terms, options, found: &mut dyn FnMut(Layout)| {
            if terms.long && matches!(engine, EngineKind::Nestbolt | EngineKind::Dunnock) {
                turn::solve(job, terms, options, &mut plain, found)
            } else {
                plain(job, terms, options, found)
            }
        };
        repeat::solve(&mut run, &job, &terms, options, &mut found)
    };
    send(match run() {
        Ok(()) => Message::Done,
        Err(e) => Message::Failed { message: format!("{e:#}") },
    });
}
