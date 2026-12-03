//! Colour themes, through the real binary (headless): `--theme <id>[:dark|:light]` draws any of OpenCode's 47 themes, the picker (the palette's "Theme…" and the
//! Settings page's theme cards) previews, restores and applies, and every theme draws the sidebar, a terminal, the palette and the next Changes view with
//! text that can be read: the contrast of each text is measured from the pixels of the render, not from the tokens it was meant to be drawn with.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

mod common;

/// A headless render: its pixels and the element tree of the same frame.
struct Shot {
    width: u32,
    pixels: Vec<u8>,
    elements: Vec<Value>,
    scale: f64,
}

impl Shot {
    /// The first element whose key is `key`.
    fn key(&self, key: &str) -> Option<&Value> {
        self.elements.iter().find(|e| e["key"] == key)
    }

    /// The first element whose path ends with `suffix`.
    fn ending(&self, suffix: &str) -> Option<&Value> {
        self.elements.iter().find(|e| e["path"].as_str().is_some_and(|p| p.ends_with(suffix)))
    }

    fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        self.elements.iter().filter_map(|e| e["key"].as_str()).filter(|k| k.starts_with(prefix)).map(str::to_owned).collect()
    }

    fn fill(&self, key: &str) -> String {
        self.key(key).and_then(|e| e["fill"].as_str()).unwrap_or_default().to_owned()
    }

    /// The pixels of the rectangle `r` (points), as RGB.
    fn region(&self, r: [f64; 4]) -> Vec<[u8; 3]> {
        let (x0, y0) = ((r[0] * self.scale).floor().max(0.0) as usize, (r[1] * self.scale).floor().max(0.0) as usize);
        let (x1, y1) = (((r[0] + r[2]) * self.scale).ceil() as usize, ((r[1] + r[3]) * self.scale).ceil() as usize);
        let width = self.width as usize;
        let mut out = Vec::new();
        for y in y0..y1 {
            for x in x0..x1.min(width) {
                let i = (y * width + x) * 4;
                if let Some(px) = self.pixels.get(i..i + 3) {
                    out.push([px[0], px[1], px[2]]);
                }
            }
        }
        out
    }

    fn rect(e: &Value) -> [f64; 4] {
        let r = &e["rect"];
        [r[0].as_f64().unwrap_or(0.0), r[1].as_f64().unwrap_or(0.0), r[2].as_f64().unwrap_or(0.0), r[3].as_f64().unwrap_or(0.0)]
    }
}

fn luminance(c: [u8; 3]) -> f64 {
    let channel = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The contrast of the text inside the rectangle `r`: the ground is the colour most of the rectangle is, the ink the pixel furthest from it (the anti-aliased
/// edge of a glyph is nearer to the ground than its stem is, so this is the contrast of the ink itself, as far as a render can say).
fn text_contrast(shot: &Shot, r: [f64; 4]) -> Option<(f64, [u8; 3], [u8; 3])> {
    let pixels = shot.region(r);
    let mut count: HashMap<[u8; 3], usize> = HashMap::new();
    for p in &pixels {
        *count.entry(*p).or_default() += 1;
    }
    let ground = count.into_iter().max_by_key(|(_, n)| *n)?.0;
    let ink = pixels.iter().copied().max_by(|a, b| ratio(*a, ground).total_cmp(&ratio(*b, ground)))?;
    Some((ratio(ink, ground), ink, ground))
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Renders `scene` as `theme` (`--theme`: `dark`, `light`, an id, `id:light`), with a script when given, in a scratch home.
fn render(scene: &str, theme: &str, script: Option<&[Value]>, size: &str) -> Shot {
    let dir = common::tmp::Tmp::new("theme-shot");
    let (png, tree) = (dir.join("shot.png"), dir.join("tree.json"));
    let mut extra: Vec<Box<dyn AsRef<std::ffi::OsStr>>> = vec![Box::new("--snap"), Box::new(png.clone()), Box::new("--tree"), Box::new(tree.clone()), Box::new("--size"), Box::new(size.to_owned())];
    if let Some(events) = script {
        let file = dir.join("events.json");
        std::fs::write(&file, serde_json::to_string(events).unwrap()).unwrap();
        extra.push(Box::new("--script"));
        extra.push(Box::new(file));
        extra.push(Box::new("--at"));
        extra.push(Box::new("3.2"));
    }
    let args: Vec<&dyn AsRef<std::ffi::OsStr>> = extra.iter().map(|b| &**b).collect();
    common::run(scene, theme, &args);
    let (width, _, pixels) = common::read_png(&png);
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    Shot { width, pixels, elements: t["elements"].as_array().cloned().unwrap_or_default(), scale: t["scale"].as_f64().unwrap_or(2.0) }
}

fn render_scene(scene: &str, theme: &str) -> Shot {
    render(scene, theme, None, "1000x640")
}

// ---- the picker ----------------------------------------------------------------------------------------------------------------------

/// The palette's "Theme…": the palette opens, the command is typed and run.
fn open_picker() -> Vec<Value> {
    vec![
        json!({ "t": 0.3, "type": "key", "name": "p", "cmd": true, "shift": true }),
        json!({ "t": 0.7, "type": "type", "text": "Theme\u{2026}" }),
        json!({ "t": 1.2, "type": "key", "name": "Enter" }),
    ]
}

fn then(mut script: Vec<Value>, at: f64, name: &str) -> Vec<Value> {
    script.push(json!({ "t": at, "type": "key", "name": name }));
    script
}

fn shot_with(script: &[Value]) -> Shot {
    render("split", "dark", Some(script), "1280x800")
}

#[test]
fn the_palettes_theme_command_opens_a_searchable_list_of_all_the_themes_and_the_lit_row_is_shown_on_the_window() {
    let saved = render("split", "dark", None, "1280x800").fill("window");
    let opened = shot_with(&open_picker());
    assert!(opened.key("popup-menu").is_some(), "the picker is open");
    assert!(opened.key("popup-search-input").is_some() || !opened.keys_with_prefix("popup-search").is_empty(), "with a search field");
    assert!(opened.keys_with_prefix("popup-item-").len() >= 10, "and rows: {:?}", opened.keys_with_prefix("popup-item-"));
    assert!(opened.key("popup-item-oc-2").is_some(), "the saved theme is among them");
    assert_eq!(opened.fill("window"), saved, "nothing is previewed before a row is lit");
    // Moving down lights a row: the window shows that theme.
    let moved = shot_with(&then(then(then(open_picker(), 1.8, "Down"), 2.0, "Down"), 2.2, "Down"));
    assert_ne!(moved.fill("window"), saved, "the lit row's theme is on the window ({})", moved.fill("window"));
    assert!(moved.key("popup-menu").is_some());
}

#[test]
fn escape_puts_the_saved_theme_back_and_enter_keeps_the_lit_one() {
    let saved = render("split", "dark", None, "1280x800").fill("window");
    let lit = then(then(then(open_picker(), 1.8, "Down"), 2.0, "Down"), 2.2, "Down");
    let previewed = shot_with(&lit).fill("window");
    assert_ne!(previewed, saved);
    let escaped = shot_with(&then(lit.clone(), 2.6, "Escape"));
    assert!(escaped.key("popup-menu").is_none(), "Escape closes the picker");
    assert_eq!(escaped.fill("window"), saved, "and the saved theme is back");
    let entered = shot_with(&then(lit, 2.6, "Enter"));
    assert!(entered.key("popup-menu").is_none(), "Enter closes it");
    assert_eq!(entered.fill("window"), previewed, "and the theme that was lit is the window's now");
}

#[test]
fn typing_narrows_the_list_and_shows_the_first_match() {
    let saved = render("split", "dark", None, "1280x800").fill("window");
    let mut script = open_picker();
    script.push(json!({ "t": 1.8, "type": "type", "text": "dracula" }));
    let typed = shot_with(&script);
    assert_eq!(typed.keys_with_prefix("popup-item-"), ["popup-item-dracula"], "one match");
    assert_ne!(typed.fill("window"), saved, "and it is on show");
}

#[test]
fn an_unknown_theme_id_is_the_default_and_a_themes_appearance_can_be_forced() {
    let dark = render_scene("split", "dark").fill("window");
    assert_eq!(render_scene("split", "no-such-theme").fill("window"), dark, "an id that names nothing is the default theme (dark here)");
    let dracula_dark = render_scene("split", "dracula").fill("window");
    let dracula_light = render_scene("split", "dracula:light").fill("window");
    assert_ne!(dracula_dark, dark, "the theme's own colours");
    assert_ne!(dracula_light, dracula_dark, "its light half when asked for");
    assert_eq!(render_scene("split", "dracula:dark").fill("window"), dracula_dark);
}

fn settings_shot(script: &[Value]) -> Shot {
    render("settings-appearance", "dark", Some(script), "1280x2600")
}

#[test]
fn the_settings_page_shows_every_theme_as_a_card_that_searches_and_applies() {
    let closed = settings_shot(&[]);
    let cards = |shot: &Shot| shot.keys_with_prefix("theme-").into_iter().filter(|k| !["theme-bar", "theme-cards", "theme-search", "theme-none", "theme-appearance"].contains(&k.as_str())).collect::<Vec<_>>();
    assert_eq!(cards(&closed).len(), 47, "one card for each of OpenCode's themes: {:?}", cards(&closed));
    assert!(closed.key("theme-oc-2").is_some() && closed.key("theme-nord").is_some());
    // Pressing a card applies it: the window itself is in its colours.
    let picked = settings_shot(&[json!({ "t": 0.3, "type": "tap", "key": "theme-nord" })]);
    assert_ne!(picked.fill("settings-page"), closed.fill("settings-page"), "the page took the theme's colours");
    // Searching narrows the cards to what matches.
    let searched = settings_shot(&[json!({ "t": 0.3, "type": "tap", "key": "theme-search" }), json!({ "t": 0.9, "type": "type", "text": "nord" })]);
    assert_eq!(cards(&searched), ["theme-nord"], "one match");
}

// ---- every theme ---------------------------------------------------------------------------------------------------------------------

/// One text to read in a scene: where it is (the end of its element's path, or the terminal's key), and the least ratio its role needs.
struct Text {
    scene: &'static str,
    what: &'static str,
    path: &'static str,
    /// 4.5 for body text, 3.0 for muted.
    least: f64,
}

const BODY: f64 = 4.5;
const MUTED: f64 = 3.0;

const TEXTS: &[Text] = &[
    Text { scene: "sidebar", what: "a space's name", path: "space-sp1/name", least: MUTED },
    Text { scene: "sidebar", what: "the letter of a space's tile", path: "avatar-sp1/#0", least: BODY },
    Text { scene: "sidebar", what: "the agents' Working heading", path: "agents-group-sec-2/#0", least: MUTED },
    Text { scene: "sidebar", what: "the agents' Needs you heading", path: "agents-group-sec-4/#0", least: MUTED },
    Text { scene: "sidebar", what: "the agents' Done heading", path: "agents-group-sec-3/#0", least: MUTED },
    Text { scene: "sidebar", what: "the Spaces heading", path: "spaces-head/#0", least: MUTED },
    Text { scene: "sidebar", what: "an agent's name", path: "ag-t2/name", least: BODY },
    Text { scene: "split", what: "terminal text", path: "terminal:rundr-term-1", least: BODY },
    Text { scene: "split", what: "terminal text (the other pane)", path: "terminal:rundr-term-2", least: BODY },
    Text { scene: "palette", what: "a command's name", path: "palette-row-1/words/label", least: BODY },
    Text { scene: "palette", what: "a command's description", path: "palette-row-0/words/about", least: MUTED },
    Text { scene: "next-review", what: "a file's name", path: "rows/df0/inner/title/name", least: BODY },
    Text { scene: "next-review", what: "a line of code", path: "df0.c8/code/source:0:new:8", least: BODY },
    Text { scene: "next-review", what: "a line number", path: "df0.c8/gutter/nn/#0", least: MUTED },
];

/// Where a [`Text`] is in a shot, in points: an element by the end of its path, or the first line of a terminal (the grid's top left, where the prompt is).
fn where_is(shot: &Shot, text: &Text) -> Option<[f64; 4]> {
    if let Some(key) = text.path.strip_prefix("terminal:") {
        let t = Shot::rect(shot.key(key)?);
        return Some([t[0] + 8.0, t[1] + 6.0, t[2].min(260.0) - 8.0, 18.0]);
    }
    Some(Shot::rect(shot.ending(text.path)?))
}

/// Every theme's id, the default first, as the picker lists them.
fn all_theme_ids() -> Vec<String> {
    let ids = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../vendor/opencode/apps/desktop/assets/themes.json")).unwrap();
    let all: Vec<Value> = serde_json::from_str(&ids).unwrap();
    let mut ids: Vec<String> = all.iter().filter_map(|t| t["id"].as_str().map(str::to_owned)).collect();
    ids.sort_by_key(|id| id != "oc-2");
    ids
}

fn theme_ids() -> Vec<String> {
    // `RUNDR_THEMES=a,b` narrows the sweep (to look at one theme); the test itself always runs every theme.
    match std::env::var("RUNDR_THEMES") {
        Ok(list) if !list.is_empty() => list.split(',').map(str::to_owned).collect(),
        _ => all_theme_ids(),
    }
}

/// One measurement: theme, appearance, scene, text, ratio, the ink and the ground it was read from.
struct Measure {
    theme: String,
    appearance: &'static str,
    text: &'static Text,
    ratio: f64,
    ink: [u8; 3],
    ground: [u8; 3],
}

/// Every theme, both appearances, the four scenes: six renders at a time.
fn sweep() -> Vec<Measure> {
    let jobs: Vec<(String, &'static str, &'static str)> =
        theme_ids().into_iter().flat_map(|id| ["dark", "light"].into_iter().flat_map(move |a| ["sidebar", "split", "palette", "next-review"].into_iter().map({
            let id = id.clone();
            move |s| (id.clone(), a, s)
        }))).collect();
    let next = Mutex::new(0usize);
    let out = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                loop {
                    let i = {
                        let mut n = next.lock().unwrap();
                        let i = *n;
                        *n += 1;
                        i
                    };
                    let Some((id, appearance, scene)) = jobs.get(i) else { break };
                    let shot = render_scene(scene, &format!("{id}:{appearance}"));
                    let mut found = Vec::new();
                    for text in TEXTS.iter().filter(|t| t.scene == *scene) {
                        let Some(r) = where_is(&shot, text) else { panic!("{id} {appearance} {scene}: no {} ({})", text.what, text.path) };
                        let (ratio, ink, ground) = text_contrast(&shot, r).unwrap_or_else(|| panic!("{id} {appearance} {scene}: nothing at {r:?}"));
                        found.push(Measure { theme: id.clone(), appearance, text, ratio, ink, ground });
                    }
                    out.lock().unwrap().extend(found);
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by(|a, b| (&a.theme, a.appearance, a.text.scene, a.text.what).cmp(&(&b.theme, b.appearance, b.text.scene, b.text.what)));
    out
}

/// What a render says of a theme's texts, against the list of themes whose texts fall short (`themes_known.txt`, one `theme appearance scene: text` a line,
/// measured, not chosen: the ink is what each theme gives that role). A text below its role's ratio that is not on the list fails the test, and so does one
/// on the list that now clears it; a text within 0.05 of its ratio is left alone either way (another platform's text rendering moves the ink by that much).
#[test]
fn every_theme_draws_the_sidebar_a_terminal_the_palette_and_next_review_with_legible_text() {
    let all = sweep();
    if let Ok(path) = std::env::var("RUNDR_WAVE1_THEME_TABLE") {
        let mut table = String::from("| theme | appearance | scene | text | ratio | needs | ink | ground |\n|---|---|---|---|---|---|---|---|\n");
        for m in &all {
            table += &format!("| {} | {} | {} | {} | {:.2}:1 | {:.1} | {} | {} |\n", m.theme, m.appearance, m.text.scene, m.text.what, m.ratio, m.text.least, hex(m.ink), hex(m.ground));
        }
        std::fs::write(path, table).unwrap();
    }
    let known = known_shortfalls();
    let name = |m: &Measure| format!("{} {} {}: {}", m.theme, m.appearance, m.text.scene, m.text.what);
    let short: Vec<&Measure> = all.iter().filter(|m| m.ratio < m.text.least).collect();
    eprintln!("{} measurements, {} below their role's ratio (themes_known.txt lists {})", all.len(), short.len(), known.len());
    let unexpected: Vec<String> = short.iter().filter(|m| m.ratio < m.text.least - 0.05 && !known.contains(&name(m).as_str())).map(|m| format!("{} {:.2}:1 (needs {:.1}) ink {} on {}", name(m), m.ratio, m.text.least, hex(m.ink), hex(m.ground))).collect();
    assert!(unexpected.is_empty(), "texts that fall short of their role's contrast and are not on the list of known ones:\n{}", unexpected.join("\n"));
    let cleared: Vec<&&str> = known.iter().filter(|k| all.iter().any(|m| name(m) == **k && m.ratio >= m.text.least + 0.05)).collect();
    assert!(cleared.is_empty(), "known short-fallers that now clear their ratio: take them off themes_known.txt: {cleared:?}");
    let missing: Vec<&&str> = known.iter().filter(|k| !all.iter().any(|m| name(m) == **k)).collect();
    assert!(missing.is_empty(), "themes_known.txt names texts that are not measured: {missing:?}");
}

/// What `themes_known.txt` lists, a text a line: `theme appearance scene: text`.
fn known_shortfalls() -> Vec<&'static str> {
    include_str!("themes_known.txt").lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect()
}

/// How many texts `themes_known.txt` lists. The list is the findings of the sweep above, which holds every text it measures to its role's contrast
/// except these; it can only shrink. The sweep already fails a text that falls short and is not listed, and one that is listed and now clears its ratio,
/// but it cannot stop the next shortfall being added to the file to make it pass: this count does. A fixed text comes off the file and this number goes
/// down with it (never up).
const KNOWN_SHORTFALLS: usize = 55;

#[test]
fn the_list_of_known_shortfalls_only_shrinks() {
    let n = known_shortfalls().len();
    assert!(n <= KNOWN_SHORTFALLS, "themes_known.txt lists {n} texts, more than the {KNOWN_SHORTFALLS} it was held to: fix the text's colour in the theme instead of listing it");
    assert!(n >= KNOWN_SHORTFALLS, "themes_known.txt lists {n} texts, fewer than {KNOWN_SHORTFALLS}: lower KNOWN_SHORTFALLS to {n} so the list cannot grow back");
}

#[test]
fn every_known_shortfall_names_a_theme_an_appearance_a_scene_and_a_text_that_are_measured_and_none_twice() {
    let ids = all_theme_ids();
    let mut seen = std::collections::HashSet::new();
    for line in known_shortfalls() {
        let (head, what) = line.split_once(": ").unwrap_or_else(|| panic!("{line:?}: not `theme appearance scene: text`"));
        let [theme, appearance, scene] = head.split(' ').collect::<Vec<_>>()[..] else { panic!("{line:?}: not `theme appearance scene: text`") };
        assert!(ids.iter().any(|i| i == theme), "{line:?}: no theme {theme:?}");
        assert!(["dark", "light"].contains(&appearance), "{line:?}: no appearance {appearance:?}");
        assert!(TEXTS.iter().any(|t| t.scene == scene && t.what == what), "{line:?}: no text {what:?} is measured in {scene:?}");
        assert!(seen.insert(line), "{line:?} is listed twice");
    }
}
