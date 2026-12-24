# div2loot

Reads the targeted loot from a *The Division 2* map screenshot. Any resolution from 720p up, any
aspect ratio. One Rust binary, no Python, OpenCV, model file or server.

```sh
cargo build --release
./target/release/div2loot map.png           # JSON
./target/release/div2loot --table map.png   # readable table
```

Open the full map, show Targeted Loot, take a screenshot. PNG, JPEG, WebP and BMP all work.
D.C., New York, Brooklyn and Central Park are recognised automatically.

To capture the primary monitor directly:

```sh
cargo build --release --features capture
./target/release/div2loot --capture
```

`--capture` grabs the screen as it is, so the map has to be open at that moment.

## Output

Each location has a `status`:

| Status | Meaning |
|---|---|
| `confident` | Safe to use. This is the only status that fills in `loot`. |
| `review` | Probably right, but something is off. See `warnings`. |
| `unknown` | No reliable reading. `candidates` holds the best guesses. |
| `empty` | No loot icon is shown there. |

`kind` is one of `mission`, `stronghold`, `offsite`, `manhunt`, `classified_assignment`, `district` or
`dark_zone`, so you can filter out what you don't need.

## As a library

```rust
let scanner = div2loot::Scanner::new(); // keep this around, it holds the templates
let report = scanner.scan(&image, None)?;
```

## How it works

1. **Locate.** Try the game's default view for each map. If the icons aren't where they should be, find
   icon-like shapes anywhere on screen and match the angles between them to each map's layout. Angles
   don't change with resolution, aspect ratio, zoom or pan. (`locate.rs`)
2. **Measure icon size.** The game doesn't tie it to the map's scale, so it is measured per screenshot.
3. **Read.** Compare each location's pixels to every icon: a quick half-resolution pass, then a precise
   one for the best eight. Overlapping icons, padlocks and the countdown bar are masked. (`score.rs`)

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
