//! Tarayıcıdaki demoda ERP bağlantısı yoktur; aynı adlar derlensin diye boş karşılıkları.
use anyhow::Result;
use rusqlite::Connection;
use serde_json::Value;

use crate::{
    App,
    messages::{Code, fail},
};

pub const SCHEMA: &str = include_str!("erp/schema.sql");

#[derive(Default)]
pub struct Live;

pub fn released(_: &Connection, _: i64) -> Result<()> {
    Ok(())
}

pub fn cancelled(_: &Connection, _: i64) -> Result<()> {
    Ok(())
}

pub fn cut(_: &Connection, _: i64) -> Result<()> {
    Ok(())
}

pub fn undone(_: &Connection, _: i64) -> Result<()> {
    Ok(())
}

pub fn scrapped(_: &Connection, _: i64) -> Result<()> {
    Ok(())
}

pub fn guard_order(_: &Connection, _: &crate::shop::Order) -> Result<()> {
    Ok(())
}

pub fn guard_stock(_: &Connection, _: &crate::shop::Stock) -> Result<()> {
    Ok(())
}

pub fn guard_remove(_: &Connection, _: &str, _: i64) -> Result<()> {
    Ok(())
}

pub fn wants_report(_: &Connection) -> bool {
    false
}

pub fn tick(_: &App) {}

pub fn run(_: &App, _: &str, _: &Value) -> Result<Value> {
    Err(fail(Code::DesktopOnly, &[]))
}
