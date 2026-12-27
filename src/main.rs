//! Local, sourced memory. Both transports share the same dispatcher and store.
mod check;
mod external;
mod http;
mod legacy;
mod picker;
mod record;
mod rpc;
mod search;
mod store;

use external::Route;
use std::io::{self, BufRead, Write};
use std::{env, path::PathBuf};

#[derive(Debug)]
enum Failure {
    Busy,
    Method,
    Params,
    Invalid(&'static str),
    Internal,
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy) {
            Self::Busy
        } else {
            Self::Internal
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;
type AppResult = std::result::Result<(), Box<dyn std::error::Error + Send + Sync>>;

struct Server {
    db: rusqlite::Connection,
    legacy: bool,
    review: bool,
    picker: Route,
    consensus: bool,
    embedder: Route,
}

fn stdio(server: &mut Server) -> AppResult {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if let Some(reply) = server.handle(&line) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn main() -> AppResult {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let (legacy, port) = match args.as_slice() {
        [] => (false, None),
        [flag] if flag == "--picker" => return picker::run(),
        [flag] if flag == "--legacy" => (true, None),
        [flag, port] if flag == "--http" => (false, Some(port.parse()?)),
        _ => return Err("usage: mem [--legacy | --http PORT | --picker]".into()),
    };
    let default = if legacy {
        "legacy.sqlite3"
    } else {
        "memory.sqlite3"
    };
    let path = PathBuf::from(env::var_os("MEM_DB").unwrap_or_else(|| default.into()));
    let db = store::open(&path, legacy).map_err(|e| format!("cannot open database: {e:?}"))?;
    let mut server = Server {
        db,
        legacy,
        review: env::var("MEM_ENABLE_CHECK").as_deref() == Ok("1"),
        picker: Route::picker().map_err(|_| "invalid MEM_PICKER")?,
        consensus: match env::var("MEM_CONSENSUS").as_deref() {
            Ok("2") => true,
            Ok("1") | Err(env::VarError::NotPresent) => false,
            _ => return Err("MEM_CONSENSUS must be 1 or 2".into()),
        },
        embedder: Route::embedder().map_err(|_| "invalid MEM_EMBED")?,
    };
    match port {
        Some(port) => http::run(&mut server, port),
        None => stdio(&mut server),
    }
}
