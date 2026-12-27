//! Yalnız geliştirme için: arayüzü tarayıcıda denemek üzere `App`i yerel HTTP ile açar.
//! Dağıtılan uygulamada sunucu yoktur. Kullanım: `cargo run --release -p snp-app --example sunucu -- <veri klasörü>`
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
};

use anyhow::{Context, Result};
use snp_app::{App, Config, Tools, worker};

fn serve(app: &App, stream: TcpStream) -> Result<()> {
    let mut input = BufReader::new(stream.try_clone()?);
    let mut stream = stream;
    let (mut line, mut length, mut own) = (String::new(), 0usize, false);
    input.read_line(&mut line)?;
    let post = line.starts_with("POST /call ");
    loop {
        line.clear();
        input.read_line(&mut line)?;
        let l = line.trim().to_lowercase();
        if l.is_empty() {
            break;
        }
        if let Some(v) = l.strip_prefix("content-length:") {
            length = v.trim().parse()?;
        }
        // Başka bir site bu başlığı izinsiz gönderemez.
        own |= l.starts_with("x-snp:");
    }
    let (status, body) = if post && own && length < 1 << 30 {
        let mut body = vec![0; length];
        input.read_exact(&mut body)?;
        let v: serde_json::Value = serde_json::from_slice(&body)?;
        match app.call(v["name"].as_str().context("komut yok")?, v["args"].clone()) {
            Ok(v) => (200, v),
            Err(v) => (422, v),
        }
    } else {
        (404, serde_json::Value::Null)
    };
    let body = body.to_string();
    write!(stream, "HTTP/1.1 {status} -\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    Ok(())
}

fn main() -> Result<()> {
    if worker() {
        return Ok(());
    }
    let data = std::env::args().nth(1).context("veri klasörü ver")?;
    let app = App::new(Config { exe: std::env::current_exe()?, tools: Tools::vendor(), data: data.into() })?;
    let listener = TcpListener::bind("127.0.0.1:5178")?;
    println!("127.0.0.1:5178");
    for stream in listener.incoming().flatten() {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(e) = serve(&app, stream) {
                eprintln!("{e:#}");
            }
        });
    }
    Ok(())
}
