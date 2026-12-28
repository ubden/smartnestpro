//! Tarayıcıdaki demoda sunucu açılamaz; aynı adlar derlensin diye boş karşılıkları.
use anyhow::Result;
use serde_json::{Value, json};

use crate::{
    App,
    board::Board,
    messages::{Code, fail},
};

#[derive(Default)]
pub struct Panel;

pub fn random<const N: usize>() -> [u8; N] {
    [0; N]
}

pub fn walled() -> Option<bool> {
    None
}

pub fn start(_: &App, own: &Board) -> Result<()> {
    if own.on { Err(fail(Code::DesktopOnly, &[])) } else { Ok(()) }
}

pub fn stop(_: &App) {}

pub fn keep(_: &App, _: i64) {}

pub fn status(_: &App) -> Value {
    json!({ "running": false })
}
