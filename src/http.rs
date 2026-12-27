use crate::{AppResult, Server, rpc::VERSIONS};
use std::io::{Cursor, Read};
use tiny_http::{Header, Method, Request, Response, Server as Listener};

const MAX_BODY: u64 = 256 * 1024;
type Reply = Response<Cursor<Vec<u8>>>;

fn status(code: u16) -> Reply {
    Response::from_data(Vec::new()).with_status_code(code)
}

fn dispatch(server: &mut Server, req: &mut Request, authority: &str) -> Reply {
    let origin = format!("http://{authority}");
    let mut valid_host = false;
    let mut json_type = false;
    for header in req.headers() {
        let value = header.value.as_str();
        if header.field.equiv("Host") {
            if value != authority || valid_host {
                return status(403);
            }
            valid_host = true;
        } else if header.field.equiv("Origin") && value != origin {
            return status(403);
        } else if header.field.equiv("MCP-Protocol-Version") && !VERSIONS.contains(&value) {
            return status(400);
        } else if header.field.equiv("Content-Type") {
            json_type = value
                .split(';')
                .next()
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"));
        }
    }
    if !valid_host {
        return status(403);
    }
    if req.url() != "/mcp" {
        return status(404);
    }
    if req.method() != &Method::Post {
        return status(405);
    }
    if !json_type {
        return status(415);
    }
    let mut bytes = Vec::new();
    match req.as_reader().take(MAX_BODY + 1).read_to_end(&mut bytes) {
        Ok(n) if u64::try_from(n).is_ok_and(|size| size <= MAX_BODY) => (),
        Ok(_) => return status(413),
        Err(_) => return status(400),
    }
    let Some(result) = server.handle(&bytes) else {
        return status(202);
    };
    let Ok(header) = Header::from_bytes("Content-Type", "application/json") else {
        return status(500);
    };
    Response::from_string(result.to_string()).with_header(header)
}

pub(crate) fn run(server: &mut Server, port: u16) -> AppResult {
    let listener = Listener::http(("127.0.0.1", port))?;
    let authority = listener.server_addr().to_string();
    eprintln!("http://{authority}/mcp");
    for mut req in listener.incoming_requests() {
        let reply = dispatch(server, &mut req, &authority);
        if req.respond(reply).is_err() {
            eprintln!("response disconnected");
        }
    }
    Ok(())
}
