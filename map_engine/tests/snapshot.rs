//! Pins the exact output of the engine, so that a refactor cannot change a reading unnoticed.
//! `screenshots.rs` says whether readings are right; this only says whether they moved.
//!
//! After an intended change, record it again and review the diff:
//! `UPDATE_SNAPSHOT=1 cargo test --test snapshot`

use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};
use map_engine::Scanner;
use std::fmt::Write;

const PATH: &str = "tests/snapshot.txt";
const SHOTS: [&str; 5] = ["bk", "cp", "dc1", "dc2", "ny"];

/// Resize to `h` lines and place on a 2560x1440 canvas, shifted from the centre.
fn moved(img: &RgbImage, h: u32, dx: i64, dy: i64) -> RgbImage {
    let img = imageops::resize(img, img.width() * h / img.height(), h, FilterType::Triangle);
    let mut out = RgbImage::from_pixel(2560, 1440, Rgb([18, 18, 20]));
    let x = (2560 - i64::from(img.width())) / 2 + dx;
    let y = (1440 - i64::from(h)) / 2 + dy;
    imageops::replace(&mut out, &img, x, y);
    out
}

/// One line per scan, then one line of JSON per location.
fn record() -> String {
    let scanner = Scanner::new();
    let mut out = String::new();
    for shot in SHOTS {
        let img = image::open(format!("tests/shots/{shot}.jpg")).unwrap().to_rgb8();
        // The moved views do not fit the default view, so they cover the pattern search.
        let views = [
            ("zoomed in", moved(&img, 2000, 170, 110)),
            ("zoomed out", moved(&img, 1000, -200, 140)),
            ("original", img),
        ];
        for (view, img) in views {
            let r = scanner
                .scan(&img, None)
                .unwrap_or_else(|e| panic!("{shot}, {view}: {e}"));
            writeln!(out, "# {shot}, {view}: {} by {}, zoom {:.4}", r.map, r.method, r.zoom).unwrap();
            for l in &r.locations {
                writeln!(out, "{}", serde_json::to_string(l).unwrap()).unwrap();
            }
        }
    }
    out
}

#[test]
fn output_is_unchanged() {
    let got = record();
    if std::env::var_os("UPDATE_SNAPSHOT").is_some() {
        std::fs::write(PATH, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(PATH).unwrap();
    let mut scan = "";
    for (want, got) in want.lines().zip(got.lines()) {
        if want.starts_with('#') {
            scan = want;
        }
        assert_eq!(got, want, "changed in {scan}");
    }
    assert_eq!(got.lines().count(), want.lines().count(), "number of lines");
}
