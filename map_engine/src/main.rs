use map_engine::{Report, Scanner, Status};
use std::process::ExitCode;

const HELP: &str = concat!(
    "\
Reads targeted loot from a Division 2 map screenshot.

Usage: map-engine [OPTIONS] <SCREENSHOT>...

  -t, --table       Print a readable table instead of JSON
  -m, --map <ID>    Only look for this map: ",
    env!("MAP_IDS"),
    "
  -c, --capture     Capture the primary monitor instead of reading a file
                    (needs a build with --features capture)
  -s, --serve [ADDR]  Run as an HTTP scan server for the Go API, default
                      0.0.0.0:8820 (needs a build with --features serve)
  -h, --help        Show this help"
);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (mut files, mut table, mut capture, mut map) = (Vec::new(), false, false, None);
    // Outer None: not serving. Inner None: serve, resolving the address from
    // config/.env. Inner Some: an explicit address given on the command line.
    let mut serve: Option<Option<String>> = None;
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-t" | "--table" => table = true,
            "-c" | "--capture" => capture = true,
            "-m" | "--map" => map = Some(args.next().ok_or("--map needs an id")?),
            "-s" | "--serve" => {
                let addr = match args.peek() {
                    Some(n) if !n.starts_with('-') => Some(args.next().unwrap()),
                    _ => None,
                };
                serve = Some(addr);
            }
            _ if a.starts_with('-') => return Err(format!("unknown option {a}\n\n{HELP}").into()),
            _ => files.push(a),
        }
    }
    if let Some(addr) = serve {
        return run_server(addr);
    }
    if files.is_empty() && !capture {
        return Err(format!("no screenshot given\n\n{HELP}").into());
    }
    let scanner = Scanner::new();
    let show = |r: Report| -> Result<(), Box<dyn std::error::Error>> {
        if table {
            print_table(&r)
        } else {
            println!("{}", serde_json::to_string_pretty(&r)?)
        }
        Ok(())
    };
    if capture {
        show(scanner.scan(&grab()?, map.as_deref())?)?;
    }
    for f in files {
        let img = image::open(&f).map_err(|e| format!("{f}: {e}"))?.to_rgb8();
        show(scanner.scan(&img, map.as_deref()).map_err(|e| format!("{f}: {e}"))?)?;
    }
    Ok(())
}

fn print_table(r: &Report) {
    println!("{} ({}, zoom {:.2}, {:.0} ms)", r.name, r.method, r.zoom, r.elapsed_ms);
    for l in &r.locations {
        let warnings: Vec<_> = l.warnings.iter().map(|w| w.message()).collect();
        let (loot, score) = match (l.status, l.candidates.first()) {
            (Status::Empty, _) | (_, None) => ("-".to_owned(), 0.0),
            (Status::Confident, Some(c)) => (c.name.clone(), c.score),
            (_, Some(c)) => (format!("{}?", c.name), c.score),
        };
        println!(
            "  {:<40} {:<36} {:.2}  {}",
            l.location,
            loot,
            score,
            warnings.join("; ")
        );
    }
}

#[cfg(feature = "serve")]
fn run_server(explicit: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = map_engine::ServerConfig::load();
    let addr = explicit.unwrap_or_else(|| cfg.addr());
    map_engine::server::serve(&addr, cfg.workers)
}

#[cfg(not(feature = "serve"))]
fn run_server(_explicit: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    Err("this build has no server: rebuild with --features serve".into())
}

#[cfg(feature = "capture")]
fn grab() -> Result<image::RgbImage, Box<dyn std::error::Error>> {
    let monitors = xcap::Monitor::all()?;
    let monitor = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or(monitors.first())
        .ok_or("no monitor found")?;
    let shot = monitor.capture_image()?;
    let (w, h) = (shot.width(), shot.height());
    let rgb = shot.as_raw().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    image::RgbImage::from_raw(w, h, rgb).ok_or_else(|| "unexpected capture format".into())
}

#[cfg(not(feature = "capture"))]
fn grab() -> Result<image::RgbImage, Box<dyn std::error::Error>> {
    Err("this build has no screen capture: rebuild with --features capture".into())
}
