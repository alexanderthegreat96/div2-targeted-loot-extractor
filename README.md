# Division 2 Targeted Loot

Recognises a *The Division 2* full-map screenshot and returns the targeted loot for every location.
Two components:

```
map_engine/   Rust scan engine — reads loot from a screenshot at any resolution/aspect/zoom.
              Runs as a CLI or, with --features serve, as the scan service.
server/       Go HTTP API — auth, scanning, daily loot storage, icon assets, and the web UI.
```

The Go API receives screenshot uploads, forwards the bytes to the engine over HTTP
(`POST /scan/{city}`), stores the day's loot, and serves the icon images at `/assets/`. The engine
replaces the project's former Python/OpenCV sidecar: same HTTP contract, one dependency-light binary,
no model file.

## Run it with Docker

```sh
cp .env.example .env     # set DIV2_USERNAME / DIV2_PASSWORD
make up                  # build + start the api and map-engine services
# API on http://localhost:8080
make logs                # follow logs
make down                # stop
```

## Run it locally (no containers)

Two terminals:

```sh
make engine-run          # Rust engine on 127.0.0.1:8820
make run                 # Go API on :8080, pointed at the engine
```

## Development

```sh
make build        # build the Go api binary (server/bin/)
make engine-build # build the Rust engine (release, --features serve)
make check        # go fmt + vet + test
make engine-test  # cargo test
```

See [`map_engine/README.md`](map_engine/README.md) for engine internals, output format, and how to add
new loot or maps.

## Credits

Map coordinates, icon library, thresholds and the matching approach come from
[division2-targeted-loot-scanner](https://github.com/alexanderthegreat96/division2-targeted-loot-scanner),
whose calibration was contributed by laurojillian (ProtoTrack). Icons belong to Ubisoft.
