//! A small HTTP server exposing the scanner to the Go API, drop-in compatible
//! with the Python sidecar it replaces.
//!
//! Contract (unchanged from the sidecar):
//!   POST /scan/{city}   city in auto|dc|ny|bk|cp; body = raw image bytes
//!                       -> 200 ScanResult JSON
//!                       -> 400 unknown map
//!                       -> 413 image too large / empty
//!                       -> 422 could not scan (unrecognised / off-zoom / tiny)
//!                       -> 500 the engine failed; it keeps serving
//!   GET  /health        -> 200 (the engine is loaded before we start serving)
//!   GET  /              -> service description

use crate::wire::ScanResult;
use crate::{ScanError, Scanner};
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server};

/// Matches the sidecar's 24 MiB cap; the Go API caps uploads the same way.
const MAX_UPLOAD: usize = 24 * 1024 * 1024;

/// HTTP status and JSON body.
type Reply = (u16, String);

/// Build and run the server, blocking forever. `workers` accept loops share one
/// listener and one `Scanner` (its templates are read-only during a scan).
pub fn serve(addr: &str, workers: usize) -> Result<(), Box<dyn std::error::Error>> {
    let server = Server::http(addr).map_err(|e| e.to_string())?;
    let scanner = Scanner::new();
    eprintln!("map-engine serving on {addr} ({workers} workers)");

    run(Arc::new(server), workers, move |request| route(&scanner, request));
    Ok(())
}

/// Answer requests on `workers` threads until the server is unblocked.
fn run(server: Arc<Server>, workers: usize, route: impl Fn(&mut Request) -> Reply + Send + Sync + 'static) {
    let route = Arc::new(route);
    let handles: Vec<_> = (0..workers.max(1))
        .map(|_| {
            let (server, route) = (Arc::clone(&server), Arc::clone(&route));
            std::thread::spawn(move || {
                for mut request in server.incoming_requests() {
                    // One bad screenshot must not take the worker down with it. Unwind safety: scans
                    // only read the shared scanner, and the request is just answered afterwards.
                    // The panic message itself still goes to stderr.
                    let (status, body) = catch_unwind(AssertUnwindSafe(|| route(&mut request)))
                        .unwrap_or_else(|_| (500, error_json("the scan engine failed on this screenshot")));
                    let _ = request.respond(json_response(status, body));
                }
            })
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
}

fn route(scanner: &Scanner, request: &mut Request) -> Reply {
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("");
    match (request.method(), path) {
        (Method::Get, "/health") => (200, health(scanner)),
        (Method::Get, "/") => (
            200,
            r#"{"status":true,"service":"Division 2 Targeted Loot Scanner","endpoints":["/scan/{city}","/health"]}"#
                .to_string(),
        ),
        (Method::Post, p) if p.starts_with("/scan/") => {
            let city = p.trim_start_matches("/scan/").to_string();
            scan(scanner, &city, request)
        }
        _ => (404, error_json("not found")),
    }
}

/// Accepted in place of a map id: detect the map.
const AUTO: &str = "auto";

fn health(scanner: &Scanner) -> String {
    let maps: Vec<_> = std::iter::once(AUTO).chain(scanner.map_ids()).collect();
    serde_json::json!({ "status": true, "maps": maps }).to_string()
}

fn scan(scanner: &Scanner, city: &str, request: &mut Request) -> Reply {
    if city != AUTO && scanner.map_ids().all(|id| id != city) {
        return (400, error_json(&format!("unknown map: {city}")));
    }
    let mut body = Vec::new();
    if request
        .as_reader()
        .take(MAX_UPLOAD as u64 + 1)
        .read_to_end(&mut body)
        .is_err()
    {
        return (400, error_json("could not read request body"));
    }
    if body.is_empty() || body.len() > MAX_UPLOAD {
        return (413, error_json("image too large or empty (max 24 MiB)"));
    }

    let img = match image::load_from_memory(&body) {
        Ok(i) => i.to_rgb8(),
        Err(e) => return (422, error_json(&format!("could not read image: {e}"))),
    };
    let map = (city != AUTO).then_some(city);
    match scanner.scan(&img, map) {
        Ok(report) => match serde_json::to_string(&ScanResult::from_report(&report, &body)) {
            Ok(json) => (200, json),
            Err(e) => (500, error_json(&e.to_string())),
        },
        // UnknownMap can't happen here (city is validated), but map it to 400 for completeness.
        Err(e @ ScanError::UnknownMap) => (400, error_json(&e.to_string())),
        Err(e) => (422, error_json(&e.to_string())),
    }
}

fn json_response(status: u16, body: String) -> Response<std::io::Cursor<Vec<u8>>> {
    let header = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();
    Response::from_string(body).with_status_code(status).with_header(header)
}

fn error_json(msg: &str) -> String {
    serde_json::json!({ "error": msg }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    fn get(addr: SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).expect("the server should answer");
        reply
    }

    #[test]
    fn a_panic_costs_one_request_not_the_worker() {
        let server = Arc::new(Server::http("127.0.0.1:0").unwrap());
        let addr = server.server_addr().to_ip().unwrap();
        let worker = {
            let server = Arc::clone(&server);
            std::thread::spawn(move || {
                run(server, 1, |request| match request.url() {
                    "/boom" => panic!("on purpose, for the test"),
                    _ => (200, "{}".to_string()),
                })
            })
        };
        for _ in 0..2 {
            let reply = get(addr, "/boom");
            assert!(reply.starts_with("HTTP/1.1 500"), "{reply}");
            assert!(reply.contains(r#"{"error":"#), "{reply}");
            assert!(get(addr, "/").starts_with("HTTP/1.1 200"));
        }
        server.unblock();
        worker.join().unwrap();
    }
}
