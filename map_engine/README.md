# map-engine

Reads the targeted loot from a *The Division 2* map screenshot. Any resolution from 720p up, any
aspect ratio. One Rust binary, no Python, OpenCV or model file.

```sh
cargo build --release
./target/release/map-engine map.png           # JSON
./target/release/map-engine --table map.png   # readable table
```

Open the full map, show Targeted Loot, take a screenshot. PNG, JPEG, WebP and BMP all work.
D.C., New York, Brooklyn and Central Park are recognised automatically.

To capture the primary monitor directly:

```sh
cargo build --release --features capture
./target/release/map-engine --capture
```

`--capture` grabs the screen as it is, so the map has to be open at that moment.

## As a server

The Go API (`../server`) talks to this engine over HTTP. Build with the `serve` feature and run it as
a scan service exposing `POST /scan/{city}` and `GET /health`:

```sh
cargo build --release --features serve
./target/release/map-engine --serve 0.0.0.0:8820
```

Host, port and worker count can also come from a `.env` file (`MAP_ENGINE_HOST`, `MAP_ENGINE_PORT`,
`MAP_ENGINE_WORKERS`); an explicit `--serve <addr>` overrides the address.

## Output

Each location has a `status`:

| Status | Meaning |
|---|---|
| `confident` | Safe to use. This is the only status that fills in `loot`. |
| `review` | Probably right, but something is off. See `warnings`. |
| `unknown` | No reliable reading. `candidates` holds the best guesses. |
| `empty` | No loot icon is shown there. |

Over HTTP these map to the wire statuses the API expects: `confident → candidate`, `review`,
`unknown`, `empty`.

`kind` is one of `mission`, `stronghold`, `offsite`, `manhunt`, `classified_assignment`, `district` or
`dark_zone`, so you can filter out what you don't need.

## As a library

```rust
let scanner = map_engine::Scanner::new(); // keep this around, it holds the templates
let report = scanner.scan(&image, None)?;
```

## How it works

What each source file does is listed in the [main README](../README.md#project-structure).

1. **Locate.** Try the game's default view for each map. If the icons aren't where they should be, find
   icon-like shapes anywhere on screen and match the angles between them to each map's layout. Angles
   don't change with resolution, aspect ratio, zoom or pan. (`locate.rs`,
   `shapes.rs`, `layout.rs`)
2. **Measure icon size.** The game doesn't tie it to the map's scale, so it is measured per screenshot.
3. **Read.** Compare each location's pixels to every icon: a quick half-resolution pass, then a precise
   one for the best eight. (`matcher.rs`) Overlapping icons, padlocks and the countdown bar are masked.
   (`field.rs`, `lock.rs`)
4. **Decide.** Check the score and its lead over the runner-up against the thresholds. (`verdict.rs`)

## Changing the data

- **New loot:** add `icons/<group>/<id>.png`, add its name to `data/names.json`, rebuild.
- **New location:** add it to `data/maps.json`. Coordinates are for a 2048x1152 default view.
- **Thresholds:** `data/rules.json`.

## Known limits

- Tens Nightclub: Zodiac and the Nightclub Infiltration assignment are drawn on top of each other, so
  that spot is never reported as confident.
- At least five icons must be visible to recognise a map.
- Ultrawide, 16:10, 4:3 and zoomed views were tested by reshaping 16:9 screenshots, not on real ones.
- The top right off-map site in D.C. is listed as "Unnamed site": the HUD hides its label.

## Credits

Map coordinates, icon library, thresholds and the matching approach come from
[division2-targeted-loot-scanner](https://github.com/alexanderthegreat96/division2-targeted-loot-scanner),
whose calibration was contributed by laurojillian (ProtoTrack). Icons belong to Ubisoft.
