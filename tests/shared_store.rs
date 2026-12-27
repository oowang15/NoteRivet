//! Inter-process cuts which did not exist in the three-tool contract.
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn rpc(name: &str, args: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})
}

fn save(label: &str) -> Value {
    rpc(
        "remember",
        &json!({"text":label,"subject":"lab","kind":"decision","verdict":"accepted",
        "source":{"who":"author","when":"2026-12-22","where":"line 3"}}),
    )
}

fn peer(path: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mem"));
    cmd.env("MEM_DB", path)
        .env("MEM_EMBED", "off")
        .env("MEM_PICKER", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    cmd
}

fn collect(mut cmd: Command, requests: &[Value]) -> Vec<Value> {
    let mut child = cmd.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    for msg in requests {
        writeln!(input, "{msg}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    std::str::from_utf8(&out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn two_fresh_writers_share_a_single_sequence_and_read_each_others_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fresh");
    let start = std::sync::Barrier::new(2);
    let mut ids = std::thread::scope(|scope| {
        let workers = ["left", "right"].map(|name| {
            let start = &start;
            let path = &path;
            scope.spawn(move || {
                let writes = (0..20)
                    .map(|i| save(&format!("{name} {i}")))
                    .collect::<Vec<_>>();
                start.wait();
                collect(peer(path), &writes)
            })
        });
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .map(|r| r["result"]["structuredContent"]["id"].as_i64().unwrap())
            .collect::<Vec<_>>()
    });
    ids.sort_unstable();
    assert_eq!(ids, (1..=40).collect::<Vec<_>>());
    let reads = ["left 19", "right 19"].map(|q| rpc("find", &json!({"query":q,"need":"test"})));
    let found = collect(peer(&path), &reads);
    assert_eq!(
        found[0]["result"]["structuredContent"]["memory"]["text"],
        "left 19"
    );
    assert_eq!(
        found[1]["result"]["structuredContent"]["memory"]["text"],
        "right 19"
    );
}

#[test]
#[cfg(unix)]
fn a_picker_answer_cannot_resurrect_a_decision_replaced_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let mut new = save("use green");
    new["params"]["arguments"]["supersedes"] = json!(1);
    let shell = r#"read -r req; printf '%s\n' "$1" | MEM_PICKER=off "$2" >/dev/null || exit 1; printf '{"id":1,"confidence":1}\n'"#;
    let mut command = peer(&path);
    command.env(
        "MEM_PICKER",
        json!([
            "sh",
            "-c",
            shell,
            "fixture",
            new.to_string(),
            env!("CARGO_BIN_EXE_mem")
        ])
        .to_string(),
    );
    let response = collect(
        command,
        &[
            save("use red"),
            rpc("find", &json!({"query":"red","need":"colour"})),
        ],
    );
    assert_eq!(response[1]["result"]["isError"], true);
    let found = collect(
        peer(&path),
        &[rpc("find", &json!({"query":"green","need":"colour"}))],
    );
    assert_eq!(found[0]["result"]["structuredContent"]["memory"]["id"], 2);
}
