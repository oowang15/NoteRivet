use crate::record::Note;
use crate::{Failure, Result, Server, legacy, store};
use serde::Deserialize;
use serde_json::{Value, json};

pub(crate) const PROTOCOL: &str = "2025-11-25";
pub(crate) const VERSIONS: [&str; 4] = [PROTOCOL, "2025-06-18", "2025-03-26", "2024-11-05"];

fn catalog(review: bool) -> Value {
    let s = json!({"type":"string","minLength":1});
    let id = json!({"type":"integer","minimum":1});
    let kind = json!({"type":"string","enum":["taste","decision","standard","fact"]});
    let source = json!({"type":"object","additionalProperties":false,"required":["who","when","where"],
        "properties":{"who":s,"when":{"type":"string","format":"date"},"where":s,"quote":s,"sha":s}});
    let mut tools = json!([
        {"name":"remember","description":"Save a cited memory. Provide source.quote only for verbatim words. Use supersedes for a replacement in the same subject.",
            "inputSchema":{"type":"object","additionalProperties":false,
            "properties":{"text":s,"kind":kind,"verdict":{"type":"string","enum":["accepted","rejected","none"]},
            "source":source,"subject":s,"supersedes":id},"required":["text","kind","verdict","source","subject"]}},
        {"name":"find","description":"Start here for memory lookup. Use 'query' for the topic and 'need' for the question to resolve. Returns one applicable memory with its source and confidence, or null. Verify the source before relying on it.",
            "inputSchema":{"type":"object","additionalProperties":false,"properties":{
            "query":s,"need":s,"subject":s,"kind":kind},"required":["query","need"]}},
        {"name":"check","description":"Optional advice only. Compare a description with active subject and global (*) standards. Review each suggestion against the cited source and the work itself. Never use this result to automatically approve, reject or block work.",
            "inputSchema":{"type":"object","additionalProperties":false,"properties":{
            "text":s,"subject":s},"required":["text","subject"]}},
        {"name":"forget","description":"Permanently erase one id and verify absence.",
            "inputSchema":{"type":"object","additionalProperties":false,"properties":{"id":id},"required":["id"]}}
    ]);
    if !review && let Some(entries) = tools.as_array_mut() {
        entries.retain(|tool| tool["name"] != "check");
    }
    tools
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Delete {
    id: i64,
}

pub(crate) fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| Failure::Params)
}

impl Server {
    fn call(&mut self, name: &str, args: Value) -> Result<Value> {
        if self.legacy {
            return legacy::call(&mut self.db, name, &args);
        }
        match name {
            "remember" => {
                let note: Note = parse(args)?;
                note.validate()?;
                let vector = self.embedder.embed(&note.text);
                let id = store::save(&mut self.db, &note, vector.as_deref())?;
                Ok(json!({"id":id,"embedded":vector.is_some()}))
            }
            "check" if !self.review => Err(Failure::Params),
            "find" | "check" => {
                let revision = store::revision(&self.db)?;
                let result = if name == "find" {
                    self.find(&parse(args)?)?
                } else {
                    self.check(&parse(args)?)?
                };
                if revision != store::revision(&self.db)? {
                    return Err(Failure::Invalid(
                        "store changed during selection; discard stale result",
                    ));
                }
                Ok(result)
            }
            "forget" => {
                let Delete { id } = parse(args)?;
                store::forget(&mut self.db, id)?;
                Ok(json!({"ok":true,"verified":true}))
            }
            _ => Err(Failure::Params),
        }
    }

    fn request(&mut self, method: &str, mut params: Value) -> Result<Value> {
        match method {
            "initialize" => {
                let v = params["protocolVersion"]
                    .as_str()
                    .filter(|v| VERSIONS.contains(v))
                    .unwrap_or(PROTOCOL);
                let (protocol, version) = if self.legacy {
                    ("2024-11-05", "0.1.0")
                } else {
                    (v, env!("CARGO_PKG_VERSION"))
                };
                Ok(
                    json!({"protocolVersion":protocol,"capabilities":{"tools":{}},"serverInfo":{"name":"mem","version":version}}),
                )
            }
            "ping" => Ok(json!({})),
            "tools/list" => {
                Ok(json!({"tools":if self.legacy {legacy::tools()} else {catalog(self.review)}}))
            }
            "tools/call" => {
                let args = params.get_mut("arguments").ok_or(Failure::Params)?.take();
                let name = params["name"].as_str().ok_or(Failure::Params)?;
                match self.call(name, args) {
                    Ok(payload) => {
                        let mut result =
                            json!({"content":[{"type":"text","text":payload.to_string()}]});
                        if !self.legacy {
                            result["structuredContent"] = payload;
                        }
                        Ok(result)
                    }
                    Err(Failure::Invalid(message)) => {
                        Ok(json!({"isError":true,"content":[{"type":"text","text":message}]}))
                    }
                    Err(other) => Err(other),
                }
            }
            _ => Err(Failure::Method),
        }
    }

    pub(crate) fn handle(&mut self, body: &[u8]) -> Option<Value> {
        let Ok(mut msg) = serde_json::from_slice::<Value>(body) else {
            return Some(error(&Value::Null, -32700, "parse error"));
        };
        let params = msg.get_mut("params").map_or(Value::Null, Value::take);
        let method = msg["method"].as_str();
        if msg["jsonrpc"] != "2.0" || method.is_none() {
            return Some(error(&msg["id"], -32600, "invalid request"));
        }
        let id = msg.get("id")?;
        if !(id.is_null() || id.is_string() || id.is_number()) {
            return Some(error(&Value::Null, -32600, "invalid id"));
        }
        Some(match self.request(method?, params) {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err(Failure::Params | Failure::Invalid(_)) => error(id, -32602, "invalid parameters"),
            Err(Failure::Method) => error(id, -32601, "unknown method"),
            Err(Failure::Busy) => error(id, -32001, "database busy"),
            Err(Failure::Internal) => error(id, -32603, "local operation failed"),
        })
    }
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
