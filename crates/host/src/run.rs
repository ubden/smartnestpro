//! Ayrı süreçler. İki kullanım vardır: tek soru–tek yanıt ([`ask`]) ve satır satır sonuç veren
//! uzun iş ([`start`]). Ayrı olmalarının nedeni aynıdır: bozuk bir dosya veya takılan bir arama
//! uygulamayı kapatmamalı, durdurmak anında olmalı.
use std::{io, path::Path, time::Duration};

/// Uzun işin olayları.
pub enum Line {
    Text(String),
    /// Süreç kapandı; başka satır gelmez.
    End,
}

#[cfg(not(target_family = "wasm"))]
mod place {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        process::{Command, Stdio},
        sync::mpsc::channel,
    };

    /// Uygulamayı görünmez bir alt süreç olarak yeniden başlatır.
    fn child(exe: &Path, mode: &str) -> Command {
        let mut c = Command::new(exe);
        c.args(["--worker", mode]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c
    }

    fn closed() -> io::Error {
        io::Error::other("sürecin girişi veya çıkışı yok")
    }

    pub fn ask(exe: &Path, mode: &str, header: &[u8], bytes: &[u8], limit: Duration) -> io::Result<Option<Vec<u8>>> {
        let mut p = child(exe, mode).spawn()?;
        let (mut input, mut output) = (p.stdin.take().ok_or_else(closed)?, p.stdout.take().ok_or_else(closed)?);
        let (tx, rx) = channel();
        let reply = std::thread::scope(|s| {
            s.spawn(move || input.write_all(header).and_then(|()| input.write_all(bytes)));
            s.spawn(move || {
                let mut out = Vec::new();
                drop(tx.send(output.read_to_end(&mut out).map(|_| out)));
            });
            let reply = rx.recv_timeout(limit);
            p.kill().ok();
            p.wait().ok();
            reply
        });
        reply.ok().transpose()
    }

    pub struct Child(std::process::Child);

    impl Child {
        /// Düşük öncelik için işletim sisteminin süreci.
        pub fn process(&self) -> Option<&std::process::Child> {
            Some(&self.0)
        }

        pub fn kill(&mut self) {
            self.0.kill().ok();
        }

        pub fn wait(&mut self) {
            self.0.wait().ok();
        }
    }

    pub fn start(exe: &Path, mode: &str, threads: usize, request: String, sink: impl Fn(Line) + Send + 'static) -> io::Result<Child> {
        let mut child = child(exe, mode).env("RAYON_NUM_THREADS", threads.to_string()).spawn()?;
        let out = child.stdout.take().ok_or_else(closed)?;
        let mut input = child.stdin.take().ok_or_else(closed)?;
        std::thread::spawn(move || {
            // Girdi, süreç bitene kadar açık tutulur; kapanması "ana süreç öldü" demektir.
            input.write_all(request.as_bytes()).and_then(|()| input.write_all(b"\n")).and_then(|()| input.flush()).ok();
            BufReader::new(out).lines().map_while(Result::ok).for_each(|l| sink(Line::Text(l)));
            sink(Line::End);
        });
        Ok(Child(child))
    }
}

/// Tarayıcı: sayfanın kodu [`connect`] ile üç işlevini verir, gelen satırları [`line`] ile bildirir.
#[cfg(target_family = "wasm")]
mod place {
    use super::*;
    use std::{
        collections::BTreeMap,
        sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    };

    pub struct Page {
        /// Soruyu yalıtılmış bir kopyaya sorar; hata, kopyanın çöktüğü anlamına gelir.
        pub ask: fn(mode: &str, input: &[u8]) -> Result<Vec<u8>, String>,
        pub start: fn(id: u32, mode: &str, request: &str),
        pub stop: fn(id: u32),
    }

    static PAGE: OnceLock<Page> = OnceLock::new();

    type Sink = Box<dyn Fn(Line) + Send>;
    static OPEN: Mutex<BTreeMap<u32, Sink>> = Mutex::new(BTreeMap::new());

    fn open() -> MutexGuard<'static, BTreeMap<u32, Sink>> {
        OPEN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn page() -> io::Result<&'static Page> {
        PAGE.get().ok_or_else(|| io::Error::other("sayfa bağlanmadı"))
    }

    pub fn connect(page: Page) {
        PAGE.set(page).ok();
    }

    /// Bir işin satırı veya sonu; durdurulmuş işin geciken satırları düşer.
    pub fn line(id: u32, line: Line) {
        let mut all = open();
        let end = matches!(line, Line::End);
        if let Some(sink) = all.get(&id) {
            sink(line);
        }
        if end {
            all.remove(&id);
        }
    }

    pub fn ask(_: &Path, mode: &str, header: &[u8], bytes: &[u8], _: Duration) -> io::Result<Option<Vec<u8>>> {
        // Yanıt vermeden çöken kopya, boş yanıt veren süreç gibidir.
        Ok(Some((page()?.ask)(mode, &[header, bytes].concat()).unwrap_or_default()))
    }

    pub struct Child(u32);

    impl Child {
        pub fn process(&self) -> Option<&std::process::Child> {
            None
        }

        pub fn kill(&mut self) {
            if open().remove(&self.0).is_some()
                && let Ok(p) = page()
            {
                (p.stop)(self.0);
            }
        }

        pub fn wait(&mut self) {}
    }

    pub fn start(_: &Path, mode: &str, _: usize, request: String, sink: impl Fn(Line) + Send + 'static) -> io::Result<Child> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let page = page()?;
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        open().insert(id, Box::new(sink));
        (page.start)(id, mode, &request);
        Ok(Child(id))
    }
}

pub use place::Child;
#[cfg(target_family = "wasm")]
pub use place::{Page, connect, line};

/// Tek soru, tek yanıt. Süresinde yanıtlamayan süreç kapatılır ve `None` döner.
pub fn ask(exe: &Path, mode: &str, header: &[u8], bytes: &[u8], limit: Duration) -> io::Result<Option<Vec<u8>>> {
    place::ask(exe, mode, header, bytes, limit)
}

/// Uzun iş: `request` tek satır JSON'dur, her çıktı satırı `sink`'e gider.
pub fn start(exe: &Path, mode: &str, threads: usize, request: String, sink: impl Fn(Line) + Send + 'static) -> io::Result<Child> {
    place::start(exe, mode, threads, request, sink)
}
