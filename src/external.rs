use crate::{Failure, Result};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, thread};

const LIMIT: u64 = 262_144;

#[derive(Debug)]
pub(crate) enum Route {
    Off,
    Command(Vec<String>),
    Socket,
}

fn execute(argv: &[String], input: &Value, timeout: Duration) -> Option<Value> {
    let (program, parameters) = argv.split_first()?;
    let mut cmd = Command::new(program);
    cmd.args(parameters)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    let body = input.to_string();
    let writer = thread::spawn(move || writeln!(stdin, "{body}"));
    let reader = thread::spawn(move || {
        let mut data = Vec::new();
        let read = stdout.take(LIMIT + 1).read_to_end(&mut data);
        if send.send((read, data)).is_err() {
            // The receiver dropped on a deadline.
        }
    });
    let deadline = std::time::Instant::now() + timeout;
    let result = recv.recv_timeout(timeout);
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if std::time::Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(2));
            }
            _ => {
                if child.kill().is_err() && child.try_wait().ok().flatten().is_none() {
                    return None;
                }
                child.wait().ok()?;
                return None;
            }
        }
    };
    if !success {
        return None;
    }
    let (read, bytes) = result.ok()?;
    reader.join().ok()?;
    writer.join().ok()?.ok()?;
    if u64::try_from(read.ok()?).ok()? > LIMIT {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

#[cfg(unix)]
fn socket(input: &Value) -> Option<Value> {
    use std::os::unix::net::UnixStream;
    let path = env::var_os("MEM_EMBED_SOCKET").filter(|s| !s.is_empty())?;
    let mut stream = UnixStream::connect(path).ok()?;
    let timeout = Some(Duration::from_millis(1500));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    writeln!(stream, "{input}").ok()?;
    serde_json::from_reader(std::io::BufReader::new(stream.take(LIMIT))).ok()
}

#[cfg(not(unix))]
const fn socket(_: &Value) -> Option<Value> {
    None
}

impl Route {
    fn load(name: &str, default: Self) -> Result<Self> {
        let Some(value) = env::var_os(name) else {
            return Ok(default);
        };
        if value == "off" {
            return Ok(Self::Off);
        }
        let args: Vec<String> = serde_json::from_str(value.to_str().ok_or(Failure::Internal)?)
            .map_err(|_| Failure::Invalid("command must be a JSON argv array or off"))?;
        if args.first().is_none_or(String::is_empty) {
            return Err(Failure::Invalid("missing executable"));
        }
        Ok(Self::Command(args))
    }

    pub(crate) fn picker() -> Result<Self> {
        Self::load("MEM_PICKER", Self::Off)
    }

    pub(crate) fn embedder() -> Result<Self> {
        Self::load("MEM_EMBED", Self::Socket)
    }

    pub(crate) fn embed(&self, text: &str) -> Option<Vec<f32>> {
        let request = json!({"text":text});
        let mut reply = match self {
            Self::Off => return None,
            Self::Socket => socket(&request)?,
            Self::Command(cmd) => execute(cmd, &request, Duration::from_secs(3))?,
        };
        let v: Vec<f32> = serde_json::from_value(reply.get_mut("vec")?.take()).ok()?;
        if v.len() != 1024 {
            return None;
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>();
        ((norm - 1.0).abs() < 0.01).then_some(v)
    }

    pub(crate) fn pick(&self, request: &Value) -> Option<Value> {
        match self {
            Self::Off | Self::Socket => None,
            Self::Command(cmd) => {
                let limit = if request["task"] == "check" { 105 } else { 40 };
                execute(cmd, request, Duration::from_secs(limit))
            }
        }
    }

    pub(crate) const fn fallback(&self) -> &'static str {
        if matches!(self, Self::Off) {
            "disabled"
        } else {
            "unavailable"
        }
    }
}
