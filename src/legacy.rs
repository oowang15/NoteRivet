//! Opt-in wire contract of the three-tool bake-off, never the production store.
use crate::record::safe;
use crate::{Failure, Result, store};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub(crate) fn tools() -> Value {
    json!([
        {"name":"remember","description":"Legacy text insertion","inputSchema":{
            "type":"object","properties":{"text":{"type":"string"}},"required":["text"]}},
        {"name":"find","description":"Legacy literal substring search","inputSchema":{
            "type":"object","properties":{"query":{"type":"string"},"limit":{"type":"number"}},"required":["query"]}},
        {"name":"forget","description":"Erase a legacy record","inputSchema":{
            "type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}}
    ])
}

fn text(value: &Value) -> Result<&str> {
    let s = value.as_str().ok_or(Failure::Params)?;
    if s.trim().is_empty() {
        return Err(Failure::Invalid("empty text"));
    }
    Ok(s)
}

pub(crate) fn call(db: &mut Connection, name: &str, args: &Value) -> Result<Value> {
    match name {
        "remember" => {
            let s = text(&args["text"])?;
            safe(s)?;
            db.execute("INSERT INTO memories(text) VALUES (?)", [s])?;
            Ok(json!({"id":db.last_insert_rowid()}))
        }
        "find" => {
            let q = text(&args["query"])?;
            let escaped = q
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let limit = args["limit"]
                .as_f64()
                .unwrap_or(5.0)
                .floor()
                .clamp(1.0, 50.0);
            let mut stmt = db.prepare(
                "SELECT id,text FROM memories WHERE text LIKE '%'||?||'%' ESCAPE '\\' ORDER BY id DESC LIMIT ?"
            )?;
            let hits = stmt
                .query_map(params![escaped, limit], |row| {
                    Ok(json!({"id":row.get::<_,i64>(0)?,"text":row.get::<_,String>(1)?}))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(json!({"hits":hits}))
        }
        "forget" => {
            store::forget(
                db,
                args["id"]
                    .as_i64()
                    .ok_or(Failure::Invalid("integer id required"))?,
            )?;
            Ok(json!({"ok":true}))
        }
        _ => Err(Failure::Params),
    }
}
