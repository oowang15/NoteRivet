//! Drive the actual JSON-RPC process; never call the real picker from this suite.
use rusqlite::Connection;
use serde_json::{Value, json};
use std::process::Command;
mod client;
#[path = "contract/search.rs"]
mod search;
use client::{Peer, server};
use tempfile::tempdir;

fn note(text: &str) -> Value {
    json!({"text":text,"subject":"demo","kind":"standard","verdict":"accepted",
        "source":{"who":"owner","when":"2026-12-25","where":"msg:987","quote":"blue only"}})
}

fn reviewing(path: &std::path::Path) -> Command {
    let mut command = server(path);
    command.env("MEM_ENABLE_CHECK", "1");
    command
}

#[test]
fn default_server_excludes_review_from_discovery_and_direct_calls() {
    let tmp = tempdir().unwrap();
    let mut p = Peer::start(server(&tmp.path().join("demo")));
    let listed = p.rpc("tools/list", &json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    assert!(tools.iter().all(|t| t["name"] != "check"));
    let args = json!({"subject":"demo","text":"red sign"});
    let reply = p.rpc("tools/call", &json!({"name":"check","arguments":args}));
    assert_eq!(reply["error"]["code"], -32602);
}

#[test]
fn review_opt_in_requires_provenance_and_describes_four_tools() {
    let tmp = tempdir().unwrap();
    let mut p = Peer::start(reviewing(&tmp.path().join("demo")));
    let listed = p.rpc("tools/list", &json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);
    assert!(tools.iter().any(|t| t["name"] == "check"));
    let save = tools.iter().find(|t| t["name"] == "remember").unwrap();
    assert!(
        save["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .contains(&json!("source"))
    );
}

#[test]
fn refuses_unsourced_secret_and_malformed_data_before_writing() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("demo");
    let mut p = Peer::start(server(&path));
    p.refuses("remember", &json!({"text":"unsourced"}));
    for field in ["who", "when", "where"] {
        let mut input = note("not enough");
        input["source"][field] = json!("  ");
        p.refuses("remember", &input);
    }
    for (field, value) in [("kind", "rumor"), ("verdict", "maybe"), ("subject", " ")] {
        let mut input = note("not valid");
        input[field] = json!(value);
        p.refuses("remember", &input);
    }
    for sample in [
        "key = canary",
        "비밀번호 canary-secret",
        "access token canary-123456789",
        "123456789012",
        "id: AB1234567",
        "secret_key: canary",
        "password: canary",
        "API_KEY=canary",
        "token: canary",
        "sk-test-canarycanarycanary",
        "Bearer canarycanarycanary",
        "계좌번호 123-456-789012",
        "901231-1234567",
        "123-45-6789",
        "카드 4111 1111 1111 1111",
        "비밀번호는 canary",
    ] {
        p.refuses("remember", &note(sample));
        let mut nested = note("normal");
        nested["source"]["quote"] = json!(sample);
        p.refuses("remember", &nested);
    }
    assert_eq!(p.call("remember", &note("blue"))["id"], 1);
    assert!(!String::from_utf8_lossy(&std::fs::read(path).unwrap()).contains("canary"));
}

#[test]
fn refuses_old_and_cross_subject_replacements() {
    let tmp = tempdir().unwrap();
    let mut p = Peer::start(server(&tmp.path().join("db")));
    p.call("remember", &note("source"));
    let mut past = note("other");
    past["supersedes"] = json!(1);
    past["source"]["when"] = json!("2026-12-24");
    p.refuses("remember", &past);
    past["source"]["when"] = json!("2026-12-26");
    past["subject"] = json!("another");
    p.refuses("remember", &past);
    let mut quote = note("password quality training");
    quote["source"]["where"] = json!("msg:1700000000.123456");
    assert_eq!(p.call("remember", &quote)["id"], 2);
}

#[test]
fn private_and_legacy_modes_are_mutually_isolated() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("db");
    Peer::start(server(&path)).call("remember", &note("private"));
    let legacy = server(&path).arg("--legacy").output().unwrap();
    assert!(!legacy.status.success());
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    drop(db);
    assert!(!server(&path).output().unwrap().status.success());
}

#[test]
fn replaced_rule_stays_retired_after_its_successor_is_forgotten() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("demo");
    let mut p = Peer::start(reviewing(&db));
    p.call("remember", &note("use red"));
    let mut replacement = note("use blue");
    replacement["supersedes"] = json!(1);
    p.call("remember", &replacement);
    p.refuses("remember", &replacement);
    let filter = json!({"query":"use red","need":"colour"});
    assert!(p.call("find", &filter)["memory"]["id"] != 1);
    let rules = p.call("check", &json!({"subject":"demo","text":"use blue"}));
    assert_eq!(rules["checks"].as_array().unwrap().len(), 1);
    assert_eq!(rules["checks"][0]["id"], 2);
    p.call("forget", &json!({"id":2}));
    drop(p);
    let mut p = Peer::start(server(&db));
    assert_eq!(p.call("find", &filter)["memory"], Value::Null);
}

#[cfg(unix)]
fn with_reply(cmd: &mut Command, name: &str, reply: &Value) {
    cmd.env(
        name,
        json!([
            "sh",
            "-c",
            r#"read -r request; printf '%s\n' "$1""#,
            "fixture",
            reply.to_string()
        ])
        .to_string(),
    );
}

#[test]
#[cfg(unix)]
fn external_picker_can_abstain_even_when_words_match() {
    let tmp = tempdir().unwrap();
    let mut cmd = server(&tmp.path().join("demo"));
    with_reply(
        &mut cmd,
        "MEM_PICKER",
        &json!({"id":null,"confidence":0.99}),
    );
    let mut p = Peer::start(cmd);
    p.call("remember", &note("blue paint"));
    let out = p.call("find", &json!({"query":"blue","need":"brand"}));
    assert_eq!(out["picker"], "ok");
    assert_eq!(out["memory"], Value::Null);
}

#[test]
#[cfg(unix)]
fn checks_return_multiple_cited_verdicts_and_exclude_fabricated_ids() {
    let tmp = tempdir().unwrap();
    let mut cmd = reviewing(&tmp.path().join("demo"));
    with_reply(
        &mut cmd,
        "MEM_PICKER",
        &json!({"checks":[
        {"id":1,"status":"broken","why":"Paint is red."},
        {"id":2,"status":"kept","why":"Sign is present."},
        {"id":3,"status":"unsure","why":"Size not specified."},
        {"id":99,"status":"broken","why":"Fabrication."}]}),
    );
    let mut p = Peer::start(cmd);
    for text in ["blue paint", "include sign", "large sign"] {
        p.call("remember", &note(text));
    }
    let out = p.call("check", &json!({"subject":"demo","text":"red sign"}));
    let rows = out["checks"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, status) in rows.iter().zip(["broken", "kept", "unsure"]) {
        assert_eq!(row["status"], status);
        assert_eq!(row["words"], "blue only");
        assert_eq!(row["date"], "2026-12-25");
        assert_eq!(row["source"]["where"], "msg:987");
    }
}

#[test]
#[cfg(unix)]
fn forget_erases_text_and_dense_bytes_and_proves_absence() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("demo");
    let mut cmd = server(&path);
    let v = vec![0.03125_f32; 1024];
    with_reply(&mut cmd, "MEM_EMBED", &json!({"vec":v}));
    let mut p = Peer::start(cmd);
    let text = "unique-forget-probe-한글";
    p.call("remember", &note(&text.repeat(120)));
    let raw = v.first().unwrap().to_le_bytes().repeat(50);
    let present = |bytes: &[u8]| {
        std::fs::read(&path)
            .unwrap()
            .windows(bytes.len())
            .any(|b| b == bytes)
    };
    assert!(present(text.as_bytes()) && present(&raw));
    assert_eq!(p.call("forget", &json!({"id":1}))["verified"], true);
    assert!(!present(text.as_bytes()) && !present(&raw));
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    assert_eq!(
        p.call("find", &json!({"query":text,"need":"proof"}))["memory"],
        Value::Null
    );
    p.refuses("forget", &json!({"id":1}));
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn competing_writers_cannot_both_replace_the_same_entry() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("demo");
    Peer::start(server(&path)).call("remember", &note("original"));
    let barrier = std::sync::Barrier::new(2);
    let wins = std::thread::scope(|s| {
        let barrier = &barrier;
        let path = &path;
        let workers = ["first", "second"].map(|text| {
            s.spawn(move || {
                let mut p = Peer::start(server(path));
                let mut entry = note(text);
                entry["supersedes"] = json!(1);
                barrier.wait();
                let r = p.rpc("tools/call", &json!({"name":"remember","arguments":entry}));
                r["result"]["content"].is_array() && r["result"]["isError"] != true
            })
        });
        workers
            .map(|w| w.join().unwrap())
            .into_iter()
            .filter(|won| *won)
            .count()
    });
    assert_eq!(wins, 1);
}
