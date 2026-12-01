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
    render_with(scene, theme, "2", None)
}

/// The scene at `scale` (the picture is that many pixels to the point), after `script` when there is one.
fn render_with(scene: &str, theme: &str, scale: &str, script: Option<&str>) -> Render {
    let tmp = common::tmp::Tmp::new(&format!("next-{scene}-{theme}-{scale}"));
    let (tree, shot, steps) = (tmp.join("tree.json"), tmp.join("shot.png"), tmp.join("script.json"));
    let mut args: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--size", &"1280x800", &"--scale", &scale, &"--tree", &tree, &"--snap", &shot];
    if let Some(script) = script {
        std::fs::write(&steps, script).unwrap();
        args.extend([&"--script" as &dyn AsRef<std::ffi::OsStr>, &steps]);
    }
    common::run(scene, theme, &args);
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

/// WCAG contrast ratio of two opaque colours.
fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let lum = |c: [u8; 3]| {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn the_fold_row_s_text_is_4_5_to_1_or_more_on_its_fill_in_both_themes() {
    for theme in ["dark", "light"] {
        let shot = render("next-review", theme);
        let gap = shot.elements.iter().find(|e| e["key"] == "count" && e["path"].as_str().is_some_and(|p| p.contains("/df0.g"))).expect("a fold row's count");
        let r: Vec<f64> = gap["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let fill = shot.at(r[0] + r[2] + 300.0, r[1] + r[3] / 2.0);
        // The ink is the pixel of the text that is furthest from the fill in contrast: antialiasing only ever blends it towards the fill.
        let mut best = 1.0_f64;
        for dy in 0..(r[3] * shot.scale) as usize {
            for dx in 0..(r[2] * shot.scale) as usize {
                best = best.max(ratio(shot.at(r[0] + dx as f64 / shot.scale, r[1] + dy as f64 / shot.scale), fill));
            }
        }
        assert!(best >= 4.5, "{theme}: \"N unmodified lines\" reaches {best:.2}:1 on its fill {fill:?}");
    }
}

const FIND: &str = r#"[{"t":0.3,"type":"key","name":"/"},{"t":0.8,"type":"type","text":"section","every":0.03}]"#;

#[test]
fn the_find_bar_is_the_palette_s_raised_fill_at_the_diff_s_top_right_in_both_themes() {
    for (theme, layer1) in [("dark", 0x242424), ("light", 0xfafafa)] {
        let shot = render_with("next-review", theme, "2", Some(FIND));
        let (bar, col) = (shot.rect("find-bar"), shot.rect("find-host"));
        assert_eq!((bar[2], bar[3]), (bar[2], 32.0), "32 tall");
        assert_eq!(col[0] + col[2] - (bar[0] + bar[2]), 8.0, "{theme}: 8 in from the right of the diff");
        assert_eq!(bar[1] - col[1], 29.0, "{theme}: OpenCode's `HEADER_H - 4`, so over the code at the top and not under the toolbar");
        // Inside the bar's padding, left of the glass: the fill and nothing else (the old bar's literals were #121212 and #f8f8f8).
        let got = shot.at(bar[0] + 5.0, bar[1] + 16.0);
        assert!(distance(got, hex(layer1)) <= 1.0, "{theme}: the bar is {got:?}, `layer1` is {layer1:#08x}");
    }
}

#[test]
fn the_rule_under_the_header_is_one_crisp_device_pixel_at_scale_1_and_at_scale_2() {
    for (scale, theme) in [("1", "dark"), ("2", "dark"), ("1", "light"), ("2", "light")] {
        let shot = render_with("next-review", theme, scale, None);
        let rule = shot.rect("change-rule");
        let device = (rule[1] * shot.scale).round() as i64;
        let x = 800.0;
        let row = |d: i64| shot.at(x, d as f64 / shot.scale + 0.25 / shot.scale);
        let ground = row(device - 4);
        let marked: Vec<i64> = (device - 3..=device + 3).filter(|d| distance(row(*d), ground) > 5.0).collect();
        assert_eq!(marked, [device], "{theme} at scale {scale}: one device pixel row is the rule, no soft band around it ({rule:?})");
    }
}

/// The elements keyed `key` whose path goes through `under`.
fn rect_in(r: &Render, under: &str, key: &str) -> [f64; 4] {
    let e = r.elements.iter().find(|e| e["key"] == key && e["path"].as_str().is_some_and(|p| p.contains(under))).unwrap_or_else(|| panic!("no {key:?} under {under:?}"));
    let a = e["rect"].as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap(), a[3].as_f64().unwrap()]
}

/// How many pixels of the rect `[x, y, w, h]` (points) are clearly red: the danger ink, not the muted grey of the other notes.
fn reds(r: &Render, [x, y, w, h]: [f64; 4]) -> usize {
    let mut n = 0;
    for py in (y as usize)..((y + h) as usize) {
        for px in (x as usize)..((x + w) as usize) {
            let [red, g, b] = r.at(px as f64, py as f64);
            n += usize::from(red > g.saturating_add(40) && red > b.saturating_add(40));
        }
    }
    n
}

#[test]
fn the_count_of_failing_checks_is_in_the_danger_ink_and_the_other_notes_of_the_page_are_muted() {
    for theme in ["dark", "light"] {
        let page = render("next-overview-discussion", theme);
        assert!(reds(&page, rect_in(&page, "overview-checks-head", "note")) > 8, "{theme}: \"1 failing\" is red");
        assert_eq!(reds(&page, rect_in(&page, "overview-discussion-head", "note")), 0, "{theme}: the discussion's count is not");
    }
}

#[test]
fn a_dialog_dims_the_whole_window_behind_it_in_both_themes() {
    for theme in ["dark", "light"] {
        let (bare, over) = (render("next-review", theme), render("next-send", theme));
        // The tree's column, far from the dialog: the same pixels, darkened by the scrim.
        let luma = |c: [u8; 3]| f64::from(c[0]) * 0.3 + f64::from(c[1]) * 0.59 + f64::from(c[2]) * 0.11;
        let (before, after) = (luma(bare.at(40.0, 700.0)), luma(over.at(40.0, 700.0)));
        assert!(after < before * 0.85, "{theme}: {before} under no dialog, {after} under the scrim");
    }
}

#[test]
fn a_toast_is_a_raised_card_in_the_lower_right_over_the_code() {
    let (bare, toasts) = (render("next-review", "dark"), render("next-toasts", "dark"));
    let title = rect_in(&toasts, "toast-content", "toast-title");
    let (x, y) = (title[0] - 6.0, title[1] + 4.0);
    assert!(x > 900.0 && y > 600.0, "lower right: {title:?}");
    assert!(distance(toasts.at(x, y), bare.at(x, y)) > 6.0, "the card has its own fill over the code: {:?} against {:?}", toasts.at(x, y), bare.at(x, y));
}
