//! Model order sensitivity and unavailable-provider behavior.
#![cfg(unix)]
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn ask(agreement: bool) -> Value {
    let temp = tempfile::tempdir().unwrap();
    // A biased wire peer always chooses the first item, so reversing must disagree.
    let fixture = r#"read -r line; case "$line" in *cyan*navy*) id=1;; *navy*cyan*) id=2;; *) exit 1;; esac; printf '{"id":%s,"confidence":0.9}\n' "$id" "#;
    let mut process = Command::new(env!("CARGO_BIN_EXE_mem"))
        .env("MEM_DB", temp.path().join("test"))
        .env("MEM_EMBED", "off")
        .env("MEM_CONSENSUS", if agreement { "2" } else { "1" })
        .env("MEM_PICKER", json!(["sh", "-c", fixture]).to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = process.stdin.take().unwrap();
    for (i, shade) in ["cyan", "navy"].iter().enumerate() {
        let args = json!({"text":format!("paint {shade}"),"kind":"fact","subject":"wall","verdict":"none",
            "source":{"who":"fixture","when":"2026-01-01","where":"test"}});
        let req = json!({"jsonrpc":"2.0","method":"tools/call","id":i,"params":{"name":"remember","arguments":args}});
        writeln!(stream, "{req}").unwrap();
    }
    let req = json!({"jsonrpc":"2.0","method":"tools/call","id":3,"params":{"name":"find","arguments":{"query":"paint","need":"colour"}}});
    writeln!(stream, "{req}").unwrap();
    drop(stream);
    let output = process.wait_with_output().unwrap();
    assert!(output.status.success());
    let r: Value = serde_json::from_str(
        std::str::from_utf8(&output.stdout)
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    r["result"]["structuredContent"].clone()
}

#[test]
fn disagreement_abstains_instead_of_trusting_position() {
    assert_eq!(ask(false)["memory"]["id"], 2);
    let answer = ask(true);
    assert_eq!(answer["picker"], "ok");
    assert_eq!(answer["memory"], Value::Null);
}
