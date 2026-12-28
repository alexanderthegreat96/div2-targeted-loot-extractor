//! Turns `icons/<group>/<id>.png` into the template bank that is embedded in the binary.
//! To add new loot: drop the icon in, add its name to `data/names.json`, rebuild.

use image::{imageops::FilterType, GrayImage, Luma};
use std::{env, fs, path::Path};

#[path = "src/bank.rs"]
mod bank;
use bank::SIZES;

const SIDE: u32 = bank::SIDE as u32;
const TIGHT: u32 = bank::TIGHT as u32;
/// Correlation from which two icons count as twins.
const SIMILAR: f32 = 0.965;

fn main() {
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=data");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/bank.rs");
    println!("cargo:rustc-env=MAP_IDS={}", map_ids());
    let names: serde_json::Value = serde_json::from_str(&fs::read_to_string("data/names.json").unwrap()).unwrap();
    let (mut items, mut bank, mut tight) = (Vec::new(), Vec::new(), Vec::new());
    for group in ["brandsets", "gearsets", "gear", "weapons"] {
        let mut files: Vec<_> = fs::read_dir(Path::new("icons").join(group))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let id = file.file_stem().unwrap().to_str().unwrap().to_owned();
            let (square, bbox) = icon_mask(&file);
            for size in SIZES {
                bank.extend(template(&square, size));
            }
            tight.extend(tight_crop(&square, bbox));
            let name = names[&id].as_str().unwrap_or(&id).to_owned();
            items.push((id, name, group));
        }
    }
    let similar = similar_pairs(&bank, items.len());
    let meta = serde_json::json!({
        "items": items.iter().map(|(id, name, group)| serde_json::json!({"id": id, "name": name, "group": group})).collect::<Vec<_>>(),
        "similar": similar,
    });
    let out = env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    fs::write(out.join("bank.bin"), bank).unwrap();
    fs::write(out.join("tight.bin"), tight).unwrap();
    fs::write(out.join("items.json"), meta.to_string()).unwrap();
}

/// The ids in `data/maps.json` as text for messages: "a, b or c".
fn map_ids() -> String {
    let maps: serde_json::Value = serde_json::from_str(&fs::read_to_string("data/maps.json").unwrap()).unwrap();
    let ids: Vec<&str> = maps
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    match ids.split_last().expect("at least one map") {
        (last, []) => (*last).to_owned(),
        (last, rest) => format!("{} or {last}", rest.join(", ")),
    }
}

/// Square greyscale mask of the glyph plus its bounding box.
fn icon_mask(file: &Path) -> (GrayImage, [u32; 4]) {
    let rgba = image::open(file)
        .unwrap_or_else(|e| panic!("{}: {e}", file.display()))
        .to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut mask = GrayImage::from_fn(w, h, |x, y| Luma([rgba.get_pixel(x, y)[3]]));
    if mask.pixels().all(|p| p[0] > 240) {
        mask = image::DynamicImage::ImageRgba8(rgba).to_luma8();
        if mask.get_pixel(0, 0)[0] > 128 {
            image::imageops::invert(&mut mask);
        }
    }
    let (lo, hi) = mask.pixels().fold((255u8, 0u8), |(l, h), p| (l.min(p[0]), h.max(p[0])));
    assert!(hi - lo >= 32, "{}: icon has no contrast", file.display());
    let k = 255.0 / f32::from(hi - lo);
    mask.pixels_mut()
        .for_each(|p| p[0] = (f32::from(p[0] - lo) * k).round() as u8);
    let side = w.max(h);
    let mut square = GrayImage::new(side, side);
    image::imageops::overlay(&mut square, &mask, ((side - w) / 2).into(), ((side - h) / 2).into());
    let mut bbox = [side, side, 0, 0];
    for (x, y, p) in square.enumerate_pixels() {
        if p[0] > 15 {
            bbox = [bbox[0].min(x), bbox[1].min(y), bbox[2].max(x + 1), bbox[3].max(y + 1)];
        }
    }
    // Tiny glyph on a big canvas: enlarge it. Otherwise the padding is intentional.
    let (bw, bh) = (bbox[2] - bbox[0], bbox[3] - bbox[1]);
    if bw.max(bh) * 2 < side {
        let (nw, nh) = (bw * side / bw.max(bh), bh * side / bw.max(bh));
        let crop = image::imageops::crop_imm(&square, bbox[0], bbox[1], bw, bh).to_image();
        let crop = image::imageops::resize(&crop, nw, nh, FilterType::CatmullRom);
        let (ox, oy) = ((side - nw) / 2, (side - nh) / 2);
        square = GrayImage::new(side, side);
        image::imageops::overlay(&mut square, &crop, ox.into(), oy.into());
        bbox = [ox, oy, ox + nw, oy + nh];
    }
    (square, bbox)
}

fn template(square: &GrayImage, size: u32) -> Vec<u8> {
    let glyph = image::imageops::resize(square, size, size, FilterType::Lanczos3);
    let mut canvas = vec![0f32; (SIDE * SIDE) as usize];
    let off = (SIDE as i32 - size as i32).div_euclid(2);
    for (x, y, p) in glyph.enumerate_pixels() {
        let (cx, cy) = (x as i32 + off, y as i32 + off);
        if (0..SIDE as i32).contains(&cx) && (0..SIDE as i32).contains(&cy) {
            canvas[(cy * SIDE as i32 + cx) as usize] = p[0].into();
        }
    }
    // Slight blur, to match how the game renders icons.
    let g: Vec<f32> = (-2..=2)
        .map(|i: i32| (-(i * i) as f32 / (2.0 * 0.52 * 0.52)).exp())
        .collect();
    let sum: f32 = g.iter().sum();
    let n = SIDE as i32;
    let pass = |src: &[f32], dx: i32, dy: i32| -> Vec<f32> {
        (0..n * n)
            .map(|i| {
                (-2..=2)
                    .map(|k| {
                        let x = (i % n + k * dx).clamp(0, n - 1);
                        let y = (i / n + k * dy).clamp(0, n - 1);
                        g[(k + 2) as usize] / sum * src[(y * n + x) as usize]
                    })
                    .sum()
            })
            .collect()
    };
    pass(&pass(&canvas, 1, 0), 0, 1)
        .into_iter()
        .map(|v| v.round() as u8)
        .collect()
}

/// The glyph cropped to its own bounds, for scale-free blob classification.
fn tight_crop(square: &GrayImage, b: [u32; 4]) -> Vec<u8> {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let side = w.max(h);
    let crop = image::imageops::crop_imm(square, b[0], b[1], w, h).to_image();
    let mut canvas = GrayImage::new(side, side);
    image::imageops::overlay(&mut canvas, &crop, ((side - w) / 2).into(), ((side - h) / 2).into());
    image::imageops::resize(&canvas, TIGHT, TIGHT, FilterType::Triangle).into_raw()
}

/// Icon pairs that are too alike to tell apart reliably.
fn similar_pairs(bank: &[u8], items: usize) -> Vec<[usize; 2]> {
    let len = (SIDE * SIDE) as usize;
    let rows: Vec<Vec<f32>> = bank
        .chunks_exact(len)
        .map(|r| {
            let mean = r.iter().map(|&v| f32::from(v)).sum::<f32>() / len as f32;
            let c: Vec<f32> = r.iter().map(|&v| f32::from(v) - mean).collect();
            let norm = c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            c.into_iter().map(|v| v / norm).collect()
        })
        .collect();
    let s = SIZES.len();
    let mut out = Vec::new();
    for i in 0..items {
        for j in i + 1..items {
            let alike = rows[i * s..(i + 1) * s].iter().any(|a| {
                rows[j * s..(j + 1) * s]
                    .iter()
                    .any(|b| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() >= SIMILAR)
            });
            if alike {
                out.push([i, j]);
            }
        }
    }
    out
}
