use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

pub(super) fn server(path: &Path) -> Command {
    let mut cmd = Command::new(std::env::var_os("MEM_TEST_BINARY").unwrap_or_else(|| {
        option_env!("CARGO_BIN_EXE_mem")
            .unwrap_or("target/debug/mem")
            .into()
    }));
    cmd.env("MEM_DB", path)
        .env_remove("MEM_ENABLE_CHECK")
        .env("MEM_EMBED", "off")
        .env("MEM_PICKER", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    cmd
}

pub(super) struct Peer(Child, BufReader<ChildStdout>);

impl Peer {
    pub(super) fn start(mut cmd: Command) -> Self {
        let mut child = cmd.spawn().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self(child, output)
    }

    pub(super) fn rpc(&mut self, method: &str, params: &Value) -> Value {
        let request = json!({"jsonrpc":"2.0","id":712,"method":method,"params":params});
        writeln!(self.0.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], 712);
        reply
    }

    pub(super) fn call(&mut self, name: &str, args: &Value) -> Value {
        let r = self.rpc("tools/call", &json!({"name":name,"arguments":args}));
        assert!(
            r["error"].is_null() && r["result"]["isError"] != true,
            "{r}"
        );
        serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    pub(super) fn refuses(&mut self, name: &str, args: &Value) {
        let r = self.rpc("tools/call", &json!({"name":name,"arguments":args}));
        assert!(
            r["error"]["code"] == -32602 || r["result"]["isError"] == true,
            "{r}"
        );
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        assert!(self.0.wait().unwrap().success());
    }
}
