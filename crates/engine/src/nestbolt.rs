use anyhow::Result;
use nestbolt_core::{clock::Timing, sheets};

use crate::{Job, Layout, Mode, NestEngine, SolveOptions, pattern, stage::area};

/// Gerçek şekil yerleştirme: `vendor/nestbolt`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nestbolt;

impl NestEngine for Nestbolt {
    fn name(&self) -> &'static str {
        "Nestbolt 0.5.0"
    }

    fn solve(&self, job: &Job, options: SolveOptions, found: &mut dyn FnMut(Layout)) -> Result<()> {
        let limited = job.stocks.iter().all(|s| s.count.is_some());
        let run = |mode: Mode, seconds: f64, found: &mut dyn FnMut(Layout)| {
            let result = sheets::optimize(
                &Job { mode, ..job.clone() },
                sheets::Options {
                    seconds: seconds.clamp(0.5, 300.0),
                    seed: options.seed,
                    first_look: true,
                    timing: if options.repeatable { Timing::Work } else { Timing::Wall },
                    // Yavaş bilgisayar aynı işi bitirebilsin.
                    time_limit: options.repeatable.then_some((seconds * 10.0).clamp(0.5, 3600.0)),
                    ..Default::default()
                },
                |_, layout| {
                    if let Some(l) = layout() {
                        found(l);
                    }
                },
            )?;
            found(result.layout);
            Ok::<_, anyhow::Error>(())
        };
        // Tek tip parçada düzenli kalıp hem anında çıkar hem de çoğu zaman yenilmesi zordur.
        for layout in pattern::layouts(job) {
            found(layout);
        }
        if job.mode != Mode::All {
            return run(job.mode, options.seconds, found);
        }
        if !limited {
            return run(Mode::All, options.seconds, found);
        }
        // Stok sınırlıysa hepsi sığmayabilir. Alan yetmiyorsa doğrudan sığdığı kadarı, yetiyorsa
        // önce tamamı denenir; neden ne olursa olsun tamamı çıkmazsa yine sığdığı kadarı verilir.
        let parts: f64 = job.parts.iter().map(|p| f64::from(p.quantity) * area(&p.geometry)).sum();
        let stock: f64 = job.stocks.iter().map(|s| f64::from(s.count.unwrap_or(0)) * s.width * s.height).sum();
        if parts < stock && run(Mode::All, options.seconds * 0.5, found).is_ok() {
            return Ok(());
        }
        let fill = if job.parts.iter().any(|p| p.priority != 1.0) { Mode::FillPriority } else { Mode::FillArea };
        run(fill, options.seconds * if parts < stock { 0.5 } else { 1.0 }, found)
    }
}
