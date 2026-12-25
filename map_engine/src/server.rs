//! A small HTTP server exposing the scanner to the Go API, drop-in compatible
//! with the Python sidecar it replaces.
//!
//! Contract (unchanged from the sidecar):
//!   POST /scan/{city}   city in auto|dc|ny|bk|cp; body = raw image bytes
//!                       -> 200 ScanResult JSON
//!                       -> 400 unknown map
//!                       -> 413 image too large / empty
//!                       -> 422 could not scan (unrecognised / off-zoom / tiny)
//!   GET  /health        -> 200 (the engine is loaded before we start serving)
//!   GET  /              -> service description

use crate::wire::ScanResult;
use crate::{ScanError, Scanner};
use std::io::Read;
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server};

/// Matches the sidecar's 24 MiB cap; the Go API caps uploads the same way.
const MAX_UPLOAD: usize = 24 * 1024 * 1024;

/// Build and run the server, blocking forever. `workers` accept loops share one
/// listener and one `Scanner` (its templates are read-only during a scan).
pub fn serve(addr: &str, workers: usize) -> Result<(), Box<dyn std::error::Error>> {
    let server = Arc::new(Server::http(addr).map_err(|e| e.to_string())?);
    let scanner = Arc::new(Scanner::new());
    eprintln!("map-engine serving on {addr} ({workers} workers)");

    let mut handles = Vec::new();
    for _ in 0..workers.max(1) {
        let (server, scanner) = (Arc::clone(&server), Arc::clone(&scanner));
        handles.push(std::thread::spawn(move || {
            for request in server.incoming_requests() {
                handle(&scanner, request);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    Ok(())
}

fn handle(scanner: &Scanner, mut request: Request) {
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("");
    let (status, body) = match (request.method(), path) {
        (Method::Get, "/health") => (200, r#"{"status":true,"maps":["auto","dc","ny","bk","cp"]}"#.to_string()),
        (Method::Get, "/") => (
            200,
            r#"{"status":true,"service":"Division 2 Targeted Loot Scanner","endpoints":["/scan/{city}","/health"]}"#.to_string(),
        ),
        (Method::Post, p) if p.starts_with("/scan/") => {
            let city = p.trim_start_matches("/scan/").to_string();
            scan(scanner, &city, &mut request)
        }
        _ => (404, error_json("not found")),
    };
    let _ = request.respond(json_response(status, body));
}

const CITIES: [&str; 5] = ["auto", "dc", "ny", "bk", "cp"];

fn scan(scanner: &Scanner, city: &str, request: &mut Request) -> (u16, String) {
    if !CITIES.contains(&city) {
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
    let map = (city != "auto").then_some(city);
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
