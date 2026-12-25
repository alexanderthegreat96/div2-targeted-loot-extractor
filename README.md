# The Division 2: Targeted Loot Extractor

Upload a *Tom Clancy's The Division 2* full-map screenshot and get back the targeted loot for every
location — mission, stronghold, control point, Dark Zone and district — at any resolution, aspect
ratio or zoom. A small Go web API in front of a fast Rust scan engine.

```
map_engine/   Rust scan engine — reads loot from a screenshot. CLI, or an HTTP
              scan service with --features serve.
server/       Go HTTP API — auth, scanning, daily loot storage, icon assets, web UI.
```

The browser (or any client) uploads a screenshot to the Go API. The API forwards the raw bytes to the
engine over HTTP (`POST /scan/{city}`), stores the day's loot, and serves the icon images at
`/assets/`. The engine recognises the map, locates every marker, and reads the icon sitting on it.

---

## Running it

### Docker (both services)

```sh
cp .env.example .env     # set DIV2_USERNAME / DIV2_PASSWORD
make up                  # build + start `api` and `map-engine`
# open http://localhost:8080
make logs                # follow logs
make down                # stop
```

### Local, no containers

Two terminals:

```sh
make engine-run          # Rust engine on 127.0.0.1:8820
make run                 # Go API on :8080, pointed at the engine
```

### Development

```sh
make build        # build the Go api binary (server/bin/)
make engine-build # build the Rust engine (release, --features serve)
make check        # go fmt + vet + test
make engine-test  # cargo test
```

Engine internals, output format, and how to add new loot or maps live in
[`map_engine/README.md`](map_engine/README.md).

---

## Why it is built this way

This project began as a Go API with a **Python scan sidecar** (OpenCV + a learned ONNX localiser). The
scanning was rewritten in Rust; the design choices below are the result.

### Rust for the scan engine

The goal of the rewrite was **speed** and **resolution independence** — reading loot from screenshots
at arbitrary resolutions, aspect ratios and zoom levels, without depending on a full-screen view at a
fixed reference zoom. Rust serves that directly:

- **No fixed-view dependency.** The locator first tries the game's default map view; if that doesn't
  fit, it finds icon-like shapes anywhere on screen and solves for the map's placement from the
  *angles between icon pairs*. Angles are invariant to resolution, zoom and pan, so only ~5 visible
  icons are needed — not a pristine full-map capture.
- **Speed and footprint.** No interpreter start-up, no model to load, no network round-trip to a
  separate CV process. Each scan is a few tens of milliseconds, parallelised across cores.
- **One dependency-light binary.** No Python, OpenCV, numpy or ONNX model. The icon template bank and
  map data are baked into the binary at build time.

Trade-off, stated honestly: the matcher solves for a **uniform scale + translation** only — it assumes
the game never rotates or non-uniformly stretches the map (almost certainly true; you pan/zoom *around*
a fixed-aspect map). Ultrawide / 16:10 / 4:3 were validated by reshaping 16:9 captures, not yet on real
hardware at those aspect ratios.

### Go for the API (kept, not rewritten)

The web layer — auth, uploads, daily loot storage, embedded static UI, `/assets/` icon serving,
`.env`/environment config — is I/O-bound glue that Go does well. Rewriting it in Rust would reproduce
identical behaviour at the cost of re-implementing sessions, the on-disk loot format and asset serving,
with no payoff. Each language stays where it is strong: Rust for the CV hot path, Go for the service
shell.

### The engine is a drop-in for the old sidecar

The Go→scanner boundary was already a clean HTTP contract (`POST /scan/{city}`, `GET /health`). The
Rust engine speaks that exact contract, so **no Go code changed** — the stack just points
`DIV2_SIDECAR_ADDR` at the Rust service instead of the Python one. The former Python sidecar, its
OpenCV/ONNX dependencies and the model file are gone.

### The response contract

The engine emits the same JSON shape the Go store and web UI already consume
(`map_engine/src/wire.rs`):

- **Statuses** map to the wire vocabulary the frontend keys off: `confident → "candidate"`, `review`,
  `unknown`, `empty`. A `candidate` with no warnings is stored as confirmed loot; anything else is a
  suggestion.
- **`imageHash`** is an in-crate SHA-256 of the upload (no crypto dependency pulled in just to label a
  scan).
- **Icon URLs** are `/assets/<group>/<id>.png`, served from `map_engine/icons/` — one icon set, used
  both for matching and for display.
- Fields the store and UI never read (`matrix`, `dimensions`) are dropped.

### Config via `env_parser_rs`

The engine reads its own settings (`MAP_ENGINE_HOST` / `MAP_ENGINE_PORT` / `MAP_ENGINE_WORKERS`) from a
`.env` file using [`env_parser_rs`](https://crates.io/crates/env_parser_rs), mirroring the Go API's
`envparser`, so both sides parse configuration the same way. An explicit `--serve <addr>` overrides.

---

## Credits

The map coordinates, icon library, detection thresholds and the core matching approach originate from
[**division2-targeted-loot-scanner**](https://github.com/alexanderthegreat96/division2-targeted-loot-scanner),
whose calibration was contributed by **laurojillian (ProtoTrack)**. This project is a Rust + Go
reimplementation of that scanner's engine and the surrounding service.

Icons and *Tom Clancy's The Division 2* are property of **Ubisoft**. This is an unofficial,
fan-made tool and is not affiliated with or endorsed by Ubisoft.
