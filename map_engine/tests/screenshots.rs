//! Real screenshots of all four maps, reshaped to other resolutions, aspect ratios and zooms.
//! `expected.json` was checked against the icons by eye.

use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};
use map_engine::{ScanError, Scanner, Status, Warning};
use std::collections::HashMap;

#[derive(serde::Deserialize)]
struct Expected {
    map: String,
    loot: HashMap<String, Option<String>>,
}

/// Scan every screenshot after `change`. No confident reading may ever be wrong, and at least
/// `share` of the visible icons must be read confidently.
fn check(share: f32, change: impl Fn(RgbImage) -> RgbImage) {
    let expected: HashMap<String, Expected> = serde_json::from_str(include_str!("expected.json")).unwrap();
    let scanner = Scanner::new();
    for (shot, want) in &expected {
        let img = change(image::open(format!("tests/shots/{shot}.jpg")).unwrap().to_rgb8());
        let report = scanner.scan(&img, None).unwrap_or_else(|e| panic!("{shot}: {e}"));
        assert_eq!(report.map, want.map, "{shot}");
        let (mut read, mut visible) = (0, 0);
        for l in &report.locations {
            let Some(loot) = want.loot.get(&l.id) else { continue };
            if let Some(got) = &l.loot {
                assert_eq!(Some(&got.id), loot.as_ref(), "{shot}: {}", l.location);
                read += 1;
            }
            visible += usize::from(loot.is_some() && !l.warnings.contains(&Warning::OutsideScreenshot));
        }
        assert!(
            read as f32 >= share * visible as f32,
            "{shot}: only {read} of {visible} read"
        );
    }
}

fn height(img: &RgbImage, h: u32) -> RgbImage {
    imageops::resize(img, img.width() * h / img.height(), h, FilterType::Triangle)
}

/// Place `img`, resized to `h` lines, on a `w` x `ch` canvas, shifted by (`dx`, `dy`) from the centre.
fn canvas(img: &RgbImage, h: u32, w: u32, ch: u32, dx: i64, dy: i64) -> RgbImage {
    let img = height(img, h);
    let mut out = RgbImage::from_pixel(w, ch, Rgb([18, 18, 20]));
    let x = (i64::from(w) - i64::from(img.width())) / 2 + dx;
    let y = (i64::from(ch) - i64::from(h)) / 2 + dy;
    imageops::replace(&mut out, &img, x, y);
    out
}

#[test]
fn original() {
    check(0.94, |i| i);
}
#[test]
fn hd_720() {
    check(0.85, |i| height(&i, 720));
}
#[test]
fn hd_1080() {
    check(0.9, |i| height(&i, 1080));
}
#[test]
fn uhd_2160() {
    check(0.9, |i| height(&i, 2160));
}
#[test]
fn ultrawide_21_9() {
    check(0.9, |i| canvas(&i, 1440, 3440, 1440, 0, 0));
}
#[test]
fn super_ultrawide_32_9() {
    check(0.9, |i| canvas(&i, 1440, 5120, 1440, 0, 0));
}
#[test]
fn tall_16_10() {
    check(0.9, |i| canvas(&i, 1080, 1920, 1200, 0, 0));
}
#[test]
fn square_4_3() {
    check(0.9, |i| canvas(&i, 1200, 1600, 1200, 0, 0));
}
#[test]
fn zoomed_in_and_panned() {
    check(0.8, |i| canvas(&i, 2000, 2560, 1440, 170, 110));
}
#[test]
fn zoomed_out_and_panned() {
    check(0.85, |i| canvas(&i, 1000, 3440, 1440, -400, 140));
}
#[test]
fn dark_display_setting() {
    check(0.85, |mut i| {
        i.iter_mut().for_each(|v| *v /= 2);
        i
    });
}

#[test]
fn rejects_images_without_a_map() {
    let scanner = Scanner::new();
    let blank = RgbImage::from_pixel(1920, 1080, Rgb([40, 40, 45]));
    assert_eq!(scanner.scan(&blank, None).unwrap_err(), ScanError::MapNotFound);
    let mirrored = imageops::flip_horizontal(&image::open("tests/shots/dc1.jpg").unwrap().to_rgb8());
    assert_eq!(scanner.scan(&mirrored, None).unwrap_err(), ScanError::MapNotFound);
    assert_eq!(
        scanner.scan(&RgbImage::new(320, 200), None).unwrap_err(),
        ScanError::TooSmall
    );
    assert_eq!(scanner.scan(&blank, Some("mars")).unwrap_err(), ScanError::UnknownMap);
}

#[test]
fn stacked_icons_are_never_confident() {
    let img = image::open("tests/shots/dc1.jpg").unwrap().to_rgb8();
    let report = Scanner::new().scan(&img, Some("dc")).unwrap();
    let zodiac = report.locations.iter().find(|l| l.id == "25").unwrap();
    assert_ne!(zodiac.status, Status::Confident);
}
