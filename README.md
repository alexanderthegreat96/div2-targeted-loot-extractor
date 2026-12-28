# The Division 2: Targeted Loot Extractor

[![CI](https://github.com/alexanderthegreat96/div2-targeted-loot-extractor/actions/workflows/ci.yml/badge.svg)](https://github.com/alexanderthegreat96/div2-targeted-loot-extractor/actions/workflows/ci.yml)

Upload a _Tom Clancy's The Division 2_ full-map screenshot and get back the targeted loot for every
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

## Preview

![admin-ui-preview](loot.png)
![admin-ui-scanner](scanner.png)
![api](api.png)

## Project structure

```
.
├── map_engine/            Rust scan engine: screenshot in, loot out
├── server/                Go HTTP API and web UI
├── sample_screenshots/    59 real map captures, by map, for trying out the scanner
├── .github/workflows/ci.yml   Checks every pull request: lint, tests and the full Docker stack
├── docker-compose.yml     Runs both services; only the API is reachable from outside
├── Dockerfile.api         Image for the Go API
├── Dockerfile.engine      Image for the Rust engine
├── Makefile               Shortcuts for building, running and testing (`make help`)
├── .env.example           Template for `.env`: login, port, dev mode, storage folders
├── api.png, loot.png, scanner.png   Screenshots used in this README
├── LICENSE                MIT, for the code
└── README.md
```

### `map_engine/`: the scan engine

A screenshot goes through these files in order:

```
lib.rs ─> locate.rs ──────────────────> score.rs ──────────────────> reading.rs
scan()    which map, and where is it?   what is at each location?    the result
          ├─ shapes.rs                  ├─ field.rs
          └─ layout.rs                  ├─ lock.rs
                                        ├─ matcher.rs
                                        └─ verdict.rs
```

| File | What it does |
| --- | --- |
| **Entry points** | |
| `src/lib.rs` | The library: `Scanner`, `Report` and `ScanError`. Runs a scan from start to finish. |
| `src/main.rs` | The command line tool: options, JSON or table output, screen capture, starting the server. |
| **Finding the map** | |
| `src/locate.rs` | Works out which map is shown and where. Tries the default view, then the pattern search, then fine-tunes. |
| `src/shapes.rs` | Pattern search, step 1: finds icon-like shapes anywhere on screen. |
| `src/layout.rs` | Pattern search, step 2: matches those shapes to a map's layout to get scale and offset. |
| **Reading the loot** | |
| `src/score.rs` | Reads one location by running the steps below. |
| `src/field.rs` | Cuts out the pixels around a location and masks whatever overlaps its icon. |
| `src/lock.rs` | Finds the padlock drawn over locked missions, so that it can be ignored. |
| `src/matcher.rs` | Compares the pixels to every icon: a quick pass for a shortlist, then a precise one. |
| `src/verdict.rs` | Turns the score and its lead over the runner-up into a status. |
| **Results** | |
| `src/reading.rs` | The result for one location: `Reading`, `Candidate` and `Status`. |
| `src/warning.rs` | Every reason to doubt a reading, and whether it rules out `confident`. |
| **Shared building blocks** | |
| `src/data.rs` | Loads the embedded maps, thresholds and icon templates. |
| `src/bank.rs` | Template sizes, shared by `build.rs` and the engine. |
| `src/sample.rs` | Reads pixels from the screenshot: resampling, white and green channels, brightness correction. |
| `src/math.rs` | Fast dot product, correlation and percentile. |
| **HTTP server** (`--features serve`) | |
| `src/server.rs` | `POST /scan/{city}` and `GET /health`, with a pool of worker threads. |
| `src/wire.rs` | The JSON format the Go API expects. |
| `src/config.rs` | Server settings from `.env`: host, port and number of workers. |
| `src/sha256.rs` | Hash of the uploaded image, used to label each scan. |
| **Build and data** | |
| `build.rs` | Turns the icons into the template bank that is baked into the binary. |
| `data/maps.json` | The four maps: every location with its name, kind and coordinates. |
| `data/names.json` | Display name of each loot icon. |
| `data/rules.json` | Score and margin thresholds for each loot group. |
| `data/lock.json` | Template of the padlock. |
| `icons/<group>/<id>.png` | The icons, in `brandsets`, `gearsets`, `gear` and `weapons`. Used for matching and shown in the web UI. |
| `Cargo.toml`, `Cargo.lock` | Dependencies and the optional features `serve` and `capture`. |
| `rustfmt.toml`, `.dockerignore` | Code formatting, and what to leave out of the Docker image. |
| `README.md` | Engine usage, how it works, and how to add loot or maps. |
| **Tests** | |
| `tests/screenshots.rs` | Are the readings right? Real screenshots at many resolutions, aspect ratios and zooms. |
| `tests/expected.json` | The correct loot for those screenshots, checked by eye. |
| `tests/snapshot.rs` | Did any reading change? Compares the full output with the recording in `tests/snapshot.txt`. |
| `tests/shots/` | The screenshots. |

After an intended change to the readings, record the snapshot again and review its diff. From
`map_engine/`, in a POSIX shell: `UPDATE_SNAPSHOT=1 cargo test --test snapshot`.

### `server/`: the Go API

| File | What it does |
| --- | --- |
| `cmd/server/main.go` | Entry point: loads the settings, connects the parts and sets up the routes. |
| `cmd/server/apikey.go` | The `apikey` command: add, remove and list API keys. |
| `internal/api/handlers.go` | The `/api/*` endpoints: login, scan, loot and health, and who may use them. |
| `internal/apikey/store.go` | Keeps the API keys in a JSON file and checks them. |
| `internal/auth/auth.go` | Login check and sessions. |
| `internal/config/config.go` | Settings from the environment and `.env`, with defaults. |
| `internal/loot/store.go` | Saves each day's loot as a JSON file and reads the latest one back. |
| `internal/scanner/client.go` | Sends screenshots to the Rust engine and parses its answer. |
| `internal/api/handlers_test.go`, `access_test.go` | Tests for the scan modes, and for who may use which endpoint. |
| `internal/apikey/store_test.go`, `internal/loot/store_test.go` | Tests for the key store and the loot store. |
| `web/embed.go` | Bakes the web UI into the binary. |
| `web/static/index.html`, `app.js` | Login and scanner page. |
| `web/static/loot-preview.html` | The day's loot at a glance, served at `/loot-preview`. |
| `web/static/style.css` | Styles for both pages. |
| `go.mod`, `go.sum` | Go dependencies. |
| `.project-root`, `.dockerignore` | Marks the root folder when looking for `.env`, and what to leave out of the Docker image. |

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

## API

Everything is served by the Go API (default `:8080`). Scanning requires an authenticated
session — call `POST /api/login` first; it sets an `HttpOnly` `session` cookie you send on subsequent
requests. Reading the loot needs an [API key](#api-keys) or that same session.

| Method & path                  | Auth   | Purpose                                                            |
| ------------------------------ | ------ | ------------------------------------------------------------------ |
| `POST /api/login`              | —      | Log in with `{"username","password"}`; sets the `session` cookie.  |
| `POST /api/logout`             | —      | Clear the session.                                                 |
| `POST /api/scan`               | cookie | Scan an uploaded screenshot.                                       |
| `GET /api/loot`                | key    | The most recent day of stored loot.                                |
| `GET /api/health`              | —      | `{"sidecar": true｜false}` — whether the scan engine is reachable. |
| `GET /assets/<group>/<id>.png` | —      | Loot icon images referenced by scan results.                       |
| `GET /`                        | —      | Web UI.                                                            |

### `POST /api/scan`

Body: raw image bytes (`application/octet-stream` — PNG, JPEG, WebP or BMP), max 24 MiB.
Query parameters:

- `map` — `auto` (default), or force one of `dc`, `ny`, `bk`, `cp`.
- `mode` — `save` (default: scan **and** persist to the day's loot), `test` (scan only, no store), or
  `legacy` (older screenshots; applies the Ember Engine / Field General glyph guard; not persisted).

Response (`200`), with `results` keyed by in-game map marker:

```jsonc
{
  "saved": true, // set by the API when the result was stored (save mode)
  "map": "dc", // detected or forced map id
  "imageHash": "c57755…", // SHA-256 of the uploaded bytes
  "elapsedMs": 40,
  "results": {
    "21": {
      // key = map marker id
      "location": "Roosevelt Island", // human-readable place name
      "status": "candidate", // see statuses below
      "score": 0.9785, // top match confidence, 0–1
      "margin": 0.3818, // how far the top match leads the runner-up
      "top": [
        // best guesses, strongest first
        {
          "item_id": "hardwired",
          "name": "Hard Wired",
          "group": "gearsets", // brandsets | gearsets | gear | weapons
          "asset": "/assets/gearsets/hardwired.png",
          "score": 0.9785,
        },
      ],
      "warnings": [], // present only when non-empty
    },
  },
}
```

**Statuses** (`status` key): `candidate` — confident read, and the only status stored as confirmed
loot (when it carries no warnings); `review` — probably right but flagged, see `warnings`; `unknown` —
no reliable read, `top` holds the best guesses; `empty` — no loot icon at that spot, `top` is empty.
In `legacy` mode a `candidate` for the shared Ember Engine glyph may be downgraded to `ambiguous`.
(The response may also carry `dimensions` and `matrix` keys as `null` — legacy fields, unused.)

Errors: `401` (not logged in), `413` (empty upload or over 24 MiB), `422` with `{"error": "…"}` (map
not recognised, image undecodable, off-zoom capture, etc.).

### API keys

An API key gives read access to `GET /api/loot` and nothing else. Send it in a header:

```sh
curl -H "X-API-Key: div2_…" http://localhost:8080/api/loot
```

`Authorization: Bearer <key>` works too. Keys have a name and are managed from the command line:

```sh
make api-key add NAME=my-bot       # prints the new key
make api-key remove NAME=my-bot
make api-key list
```

These use the local data folder. Append `DOCKER=1` for the running Docker stack, or call it without make:
`docker compose exec api server apikey list`.

Changes apply at once, without a restart. The keys are stored as plain text in `api_keys.json` in the data
folder (`DIV2_DATA_DIR`), so keep that file private.

With `DIV2_DEV_MODE=true` in `.env`, `/api/loot` needs no key. Use it for local development only. Scanning
always needs a login, in dev mode too.

### `GET /api/loot`

The most recent day of stored loot. A day runs from one in-game reset (08:00 UTC) to the next.
Needs an API key or a login, except in dev mode. With `?map=<id>` it returns just that area (`404` if it was not scanned that day).

```jsonc
{
  "date": "2026-12-25",
  "updated": "2026-12-25T14:30:13Z",
  "maps": {
    "dc": {
      "map": "dc",
      "name": "Washington, D.C.",
      "scannedAt": "2026-12-25T14:30:13Z",
      "imageHash": "c57755…",
      "locations": [
        // a list, sorted by marker
        {
          "location": "Roosevelt Island", // marker id if unnamed
          "marker": "21",
          "status": "candidate",
          "loot": "Hard Wired", // filled only for a clean candidate; "" otherwise
          "itemId": "hardwired",
          "group": "gearsets",
          "asset": "/assets/gearsets/hardwired.png",
          "score": 0.9785,
          "margin": 0.3818,
          "warnings": [],
          "suggestion": {
            "item_id": "…",
            "name": "…",
            "group": "…",
            "asset": "…",
            "score": 0.0,
          },
          // ^ an IconMatch, present only on rows that are NOT confirmed loot
        },
      ],
    },
  },
}
```

**Internal (not public):** the Go API reaches the Rust engine over `POST /scan/{city}` and
`GET /health` on `:8820`. The engine's JSON is exactly the `/api/scan` body minus the API-set `saved`
flag.

---

## Why it is built this way

The project was rebuilt this way to eliminate the need for Python's detection vectors. They are still very good,
but not very customizable in terms of handling multiple resolutions, zoom and lighting configurations. It is also
a really nice experiment to showcase what a language like Rust can do with minimal to zero dependencies on OpenCV and others.

### Rust for the scan engine

The goal of the rewrite was **speed** and **resolution independence** — reading loot from screenshots
at arbitrary resolutions, aspect ratios and zoom levels, without depending on a full-screen view at a
fixed reference zoom. Rust serves that directly:

- **No fixed-view dependency.** The locator first tries the game's default map view; if that doesn't
  fit, it finds icon-like shapes anywhere on screen and solves for the map's placement from the
  _angles between icon pairs_. Angles are invariant to resolution, zoom and pan, so only ~5 visible
  icons are needed — not a pristine full-map capture.
- **Speed and footprint.** No interpreter start-up, no model to load, no network round-trip to a
  separate CV process. Each scan is a few tens of milliseconds, parallelised across cores.
- **One dependency-light binary.** No Python, OpenCV, numpy or ONNX model. The icon template bank and
  map data are baked into the binary at build time.

Trade-off, stated honestly: the matcher solves for a **uniform scale + translation** only — it assumes
the game never rotates or non-uniformly stretches the map (almost certainly true; you pan/zoom _around_
a fixed-aspect map). Ultrawide / 16:10 / 4:3 were validated by reshaping 16:9 captures, not yet on real
hardware at those aspect ratios.

### Go for the API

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

## Credits

The map coordinates, icon library, detection thresholds and the core matching approach originate from
[**division2-targeted-loot-scanner**](https://github.com/alexanderthegreat96/division2-targeted-loot-scanner),
whose calibration was contributed by **laurojillian (ProtoTrack)**. This project is a Rust + Go
reimplementation of that scanner's engine and the surrounding service.

Icons and _Tom Clancy's The Division 2_ are property of **Ubisoft**. This is an unofficial,
fan-made tool and is not affiliated with or endorsed by Ubisoft.

## License

The code is released under the [MIT License](LICENSE). It does not cover the game icons and other game
assets, which belong to Ubisoft.
