//! The `next` Changes view, read back from a picture: what is only in the pixels (the tint of a line a note is on, the badge of a file) and not in the
//! element tree. The real binary draws a scene headless, with `--tree` (where things are) and `--snap` (the picture at scale 2); each test samples the
//! pixels at what the tree says. Flat fills are exact on any machine, so the colours are compared with a tolerance of a few levels, and "closer to"
//! between colours that are tens of levels apart.

use serde_json::Value;

mod common;

/// A run's picture and the rects of its elements, in points.
struct Render {
    elements: Vec<Value>,
    width: u32,
    pixels: Vec<u8>,
    scale: f64,
}

fn render(scene: &str, theme: &str) -> Render {
    let tmp = common::tmp::Tmp::new(&format!("next-{scene}-{theme}"));
    let (tree, shot) = (tmp.join("tree.json"), tmp.join("shot.png"));
    common::run(scene, theme, &[&"--size", &"1280x800", &"--tree", &tree, &"--snap", &shot]);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let (width, _, pixels) = common::read_png(&shot);
    Render { elements: json["elements"].as_array().unwrap().clone(), width, pixels, scale: json["scale"].as_f64().unwrap_or(1.0).max(1.0).max(width as f64 / 1280.0) }
}

impl Render {
    /// The rect `[x, y, w, h]` of the element keyed `key` (the first, when several have it).
    fn rect(&self, key: &str) -> [f64; 4] {
        let e = self.elements.iter().find(|e| e["key"] == key).unwrap_or_else(|| panic!("no element {key:?}"));
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    /// The colour of the pixel at (`x`, `y`) points.
    fn at(&self, x: f64, y: f64) -> [u8; 3] {
        let (px, py) = ((x * self.scale) as usize, (y * self.scale) as usize);
        let i = (py * self.width as usize + px) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The colour of the row keyed `key` at its right end, where there is no text.
    fn row(&self, key: &str) -> [u8; 3] {
        let r = self.rect(key);
        self.at(r[0] + r[2] - 10.0, r[1] + 12.0)
    }
}

fn hex(h: u32) -> [u8; 3] {
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(y)).powi(2)).sum::<f64>().sqrt()
}

/// What OpenCode's palette paints, measured on its own screenshots (`.desk/opencode-rune/STUDY.md` 2.4) and rundr's: the added and the removed row, the plain
/// code background, the accent at 20 % over the plain background (what a selection was) and at 6 % (what a note's line is, over each).
struct Palette {
    add: u32,
    del: u32,
    code: u32,
    selection: u32,
    note: u32,
}

const DARK: Palette = Palette { add: 0x16211a, del: 0x2b1a1b, code: 0x151515, selection: 0x1d2342, note: 0x181a23 };
const LIGHT: Palette = Palette { add: 0xf3f9f5, del: 0xfbf3f3, code: 0xfcfcfc, selection: 0xd6dcfb, note: 0xf1f3fc };

#[test]
fn a_line_with_a_note_keeps_its_added_or_removed_tint_under_a_light_wash_of_the_accent_in_both_themes() {
    for (theme, p) in [("dark", DARK), ("light", LIGHT)] {
        let shot = render("next-notes", theme);
        // Line 10 (added) carries the first note; 41 (removed and added) and 42 (unchanged) the second.
        for (key, tint, what) in [("df0.n10", p.add, "added, with a note"), ("df0.n41", p.add, "added, with a note"), ("df0.o41", p.del, "removed, with a note")] {
            let got = shot.row(key);
            assert!(distance(got, hex(tint)) < distance(got, hex(p.selection)), "{theme} {what}: {got:?} is closer to the accent ({:#08x}) than to its own tint ({tint:#08x})", p.selection);
            assert!(distance(got, hex(tint)) < 0.5 * distance(hex(tint), hex(p.selection)), "{theme} {what}: {got:?} is the tint and not half way to the accent");
            // It is washed, not bare: a line with a note is not drawn as one without.
            assert!(distance(got, hex(tint)) >= 2.0, "{theme} {what}: {got:?} has no wash over {tint:#08x}");
        }
        // An unchanged line with a note is the plain background with the same wash: the colour of the note's own band.
        let got = shot.row("df0.c42");
        assert!(distance(got, hex(p.note)) <= 3.0, "{theme} unchanged, with a note: {got:?} against {:#08x}", p.note);
        assert!(distance(got, hex(p.code)) >= 2.0);
        // A line with no note is its tint itself: the removed half of line 10.
        let plain = shot.row("df0.o10");
        assert!(distance(plain, hex(p.del)) <= 3.0, "{theme} removed, no note: {plain:?}");
    }
}

#[test]
fn the_sticky_file_header_shows_the_grey_badge_of_the_file_s_type_and_no_coloured_logo() {
    for theme in ["dark", "light"] {
        let shot = render("next-review", theme);
        // The icons of the headers in the window (a file further down is not drawn yet: its row is not built).
        let headers: Vec<&Value> = shot.elements.iter().filter(|e| e["key"] == "file-icon" && e["path"].as_str().is_some_and(|p| p.contains("/df")) && e["rect"][1].as_f64().is_some_and(|y| y + 16.0 <= 800.0)).collect();
        assert!(headers.len() >= 2, "{theme}: the headers are in the tree: {}", headers.len());
        for icon in headers {
            let r = icon["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
            let (mut lo, mut hi, mut ink) = ([255u8; 3], [0u8; 3], false);
            let backdrop = shot.at(r[0] - 4.0, r[1] + r[3] / 2.0);
            let mut spread = 0u8;
            let size = (r[2] * shot.scale) as usize;
            for dy in 0..size {
                for dx in 0..size {
                    let p = shot.at(r[0] + dx as f64 / shot.scale, r[1] + dy as f64 / shot.scale);
                    spread = spread.max(p.iter().max().unwrap() - p.iter().min().unwrap());
                    ink |= distance(p, backdrop) > 30.0;
                    for c in 0..3 {
                        lo[c] = lo[c].min(p[c]);
                        hi[c] = hi[c].max(p[c]);
                    }
                }
            }
            assert!(ink, "{theme}: the badge is drawn at {r:?}");
            // A grey badge has the same level in each channel; the Rust logo's orange is some 200 levels apart.
            assert!(spread <= 14, "{theme}: {r:?} is not grey: channels span {lo:?} to {hi:?}");
        }
    }
}
