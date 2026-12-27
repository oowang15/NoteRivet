//! Fairness under many individually durable transactions, not one big batch.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

#[test]
fn neither_writer_loses_a_request_to_the_other_writers_burst() {
    let tmp = tempfile::tempdir().unwrap();
    let barrier = std::sync::Barrier::new(2);
    let path = tmp.path().join("burst");
    let mut ids = std::thread::scope(|scope| {
        let pair=["alpha","beta"].map(|name|{
            let barrier=&barrier;
            let path=&path;
            scope.spawn(move||{
                let mut child=Command::new(env!("CARGO_BIN_EXE_mem"))
                    .env("MEM_DB",path).env("MEM_PICKER","off").env("MEM_EMBED","off")
                    .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
                let mut sink=child.stdin.take().unwrap();
                let mut output=BufReader::new(child.stdout.take().unwrap());
                writeln!(sink,"{}",json!({"jsonrpc":"2.0","id":0,"method":"ping"})).unwrap();
                let mut line=String::new();
                output.read_line(&mut line).unwrap();
                assert!(serde_json::from_str::<Value>(&line).unwrap()["result"].is_object());
                let mut completed=Vec::new();
                let mut worst=0;
                barrier.wait();
                for index in 0..200 {
                    let input=json!({"text":format!("{name} {index}"),"kind":"fact","subject":"contention","verdict":"none",
                        "source":{"who":"fixture","where":"generated","when":"2026-12-26"}});
                    let req=json!({"jsonrpc":"2.0","id":index,"method":"tools/call","params":{"name":"remember","arguments":input}});
                    let start=Instant::now();
                    writeln!(sink,"{req}").unwrap();
                    line.clear();
                    output.read_line(&mut line).unwrap();
                    let reply:Value=serde_json::from_str(&line).unwrap();
                    worst=worst.max(start.elapsed().as_millis());
                    if let Some(id)=reply["result"]["structuredContent"]["id"].as_u64() {
                        completed.push(id);
                    } else {
                        eprintln!("rejected writer={name} index={index} reply={reply}");
                        break;
                    }
                }
                drop(sink);
                assert!(child.wait().unwrap().success());
                eprintln!("writer={name} completed={} peak_wait_ms={worst}",completed.len());
                completed
            })
        });
        pair.into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect::<Vec<_>>()
    });
    ids.sort_unstable();
    assert_eq!(ids.len(), 400);
    assert_eq!(ids, (1..=400).collect::<Vec<_>>());
}
