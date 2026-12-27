//! Streamable HTTP JSON mode, stateless over a temporary loopback port.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        if self.0.try_wait().unwrap().is_none() {
            self.0.kill().unwrap();
        }
        self.0.wait().unwrap();
    }
}

#[test]
fn local_rpc_rejects_foreign_origin_and_accepts_notifications() {
    let tmp = tempfile::tempdir().unwrap();
    let mut child = Running(
        Command::new(env!("CARGO_BIN_EXE_mem"))
            .args(["--http", "0"])
            .env("MEM_ENABLE_CHECK", "1")
            .env("MEM_DB", tmp.path().join("store"))
            .env("MEM_EMBED", "off")
            .env("MEM_PICKER", "off")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut url = String::new();
    BufReader::new(child.0.stderr.take().unwrap())
        .read_line(&mut url)
        .unwrap();
    let url = url.trim();
    assert!(
        url.starts_with("http://127.0.0.1:") && url.ends_with("/mcp"),
        "{url}"
    );
    let client: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into();
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
    let post = || {
        client
            .post(url)
            .header("accept", "application/json, text/event-stream")
    };
    assert_eq!(
        post()
            .header("origin", "https://untrusted.invalid")
            .send_json(&init)
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        post()
            .header("mcp-protocol-version", "unknown")
            .send_json(&init)
            .unwrap()
            .status(),
        400
    );
    assert_eq!(client.get(url).call().unwrap().status(), 405);
    let mut response = post().send_json(&init).unwrap();
    assert_eq!(response.status(), 200);
    let body: Value = response.body_mut().read_json().unwrap();
    assert_eq!(body["result"]["protocolVersion"], "2025-11-25");
    let notification = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    assert_eq!(post().send_json(notification).unwrap().status(), 202);
    let tools = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
    let body: Value = post()
        .send_json(tools)
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(body["result"]["tools"].as_array().unwrap().len(), 4);
    let bad = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"remember","arguments":{"text":"no source"}}});
    let body: Value = post()
        .send_json(bad)
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(body["error"]["code"], -32602);
}
