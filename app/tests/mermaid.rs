//! Mermaid diagrams in a walkthrough's Read pages and in the Overview's description, through the real binary (headless): where the diagram sits in the prose
//! column, what is left as code and says so, the caps, how a diagram is moved around (the buttons, a pinch, the wheel, a drag), and the colours it is drawn
//! in, read back from the pixels of the render. `--tree` says where things are and `--snap` is the picture at scale 2.

use serde_json::Value;

mod common;

struct Render {
    elements: Vec<Value>,
    access: Value,
    width: u32,
    pixels: Vec<u8>,
    scale: f64,
}

fn render(scene: &str, theme: &str, size: &str, script: Option<&str>, at: &str) -> Render {
    let tmp = common::tmp::Tmp::new(&format!("mm-{scene}-{theme}"));
    let (tree, shot, keys) = (tmp.join("tree.json"), tmp.join("shot.png"), tmp.join("keys.json"));
    let mut extra: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--size", &size, &"--at", &at, &"--tree", &tree, &"--snap", &shot];
    if let Some(script) = script {
        std::fs::write(&keys, script).unwrap();
        extra.push(&"--script");
        extra.push(&keys);
    }
    common::run(scene, theme, &extra);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let (width, _, pixels) = common::read_png(&shot);
    let wide: f64 = size.split('x').next().unwrap().parse().unwrap();
    Render { elements: json["elements"].as_array().unwrap().clone(), access: json["accessibility"].clone(), width, pixels, scale: json["scale"].as_f64().unwrap_or(1.0).max(1.0).max(width as f64 / wide) }
}

fn find_access<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    if node["key"] == key {
        return Some(node);
    }
    node["children"].as_array()?.iter().find_map(|c| find_access(c, key))
}

impl Render {
    fn element(&self, key: &str) -> Option<&Value> {
        self.elements.iter().find(|e| e["key"] == key)
    }

    fn has(&self, key: &str) -> bool {
        self.element(key).is_some()
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        let e = self.element(key).unwrap_or_else(|| panic!("no element {key:?}"));
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    fn text(&self, key: &str) -> String {
        self.element(key).and_then(|e| e["text"].as_str()).unwrap_or_default().to_owned()
    }

    fn fill(&self, key: &str) -> String {
        self.element(key).and_then(|e| e["fill"].as_str()).unwrap_or_default().to_owned()
    }

    fn color(&self, key: &str) -> String {
        self.element(key).and_then(|e| e["color"].as_str()).unwrap_or_default().to_owned()
    }

    /// What assistive technology is told of `key`: its name and its description.
    fn told(&self, key: &str) -> (String, String, String) {
        let n = find_access(&self.access, key).unwrap_or_else(|| panic!("{key:?} is not in the accessibility tree"));
        (n["role"].as_str().unwrap_or_default().to_owned(), n["name"].as_str().unwrap_or_default().to_owned(), n["description"].as_str().unwrap_or_default().to_owned())
    }

    fn at(&self, x: f64, y: f64) -> String {
        let (px, py) = ((x * self.scale) as usize, (y * self.scale) as usize);
        let i = (py * self.width as usize + px) * 4;
        format!("#{:02x}{:02x}{:02x}", self.pixels[i], self.pixels[i + 1], self.pixels[i + 2])
    }

    /// How far right the drawing of `id` is from the start of its sheet's padding: 0 when it has not been scrolled sideways.
    fn scrolled(&self, id: &str) -> [f64; 2] {
        let (pan, drawing) = (self.rect(&format!("diagram-{id}-pan")), self.rect(&format!("diagram-{id}-drawing")));
        [pan[0] + 12.0 - drawing[0], pan[1] + 12.0 - drawing[1]]
    }
}

/// The first six hex digits of a colour the tree writes as `#rrggbbaa`.
fn rgb(tree_colour: &str) -> String {
    tree_colour.chars().take(7).collect()
}

const CLASSIC: &str = "change-read-diagram";
const NEXT: &str = "next-read-diagram";

#[test]
fn a_flowchart_and_a_sequence_diagram_stand_in_the_prose_column_between_the_paragraphs() {
    for scene in [CLASSIC, NEXT] {
        let r = render(scene, "dark", "1280x800", None, "2");
        let (prose, first, second, last) = (r.rect("read-prose"), r.rect("diagram-read-0-0"), r.rect("diagram-read-0-1"), r.rect("read-prose-2"));
        assert!(first[2] <= prose[2] + 0.5 && first[0] == prose[0], "{scene}: the card is the column's width at most and starts where the prose does: {first:?} in {prose:?}");
        assert_eq!(first[2], second[2], "{scene}: both cards are the column wide");
        assert!(prose[1] + prose[3] <= first[1] && first[1] + first[3] <= r.rect("read-prose-1")[1] && r.rect("read-prose-1")[1] + r.rect("read-prose-1")[3] <= second[1] && second[1] + second[3] <= last[1], "{scene}: prose, diagram, prose, diagram, prose, in that order");
        assert!(r.text("read-prose").starts_with("The parser now keeps the section git prints") && r.text("read-prose-1").starts_with("And this is what happens") && r.text("read-prose-2") == "Nothing else about the page changes.", "{scene}: the prose is the narration's, without the fences");
        for (id, what) in [("read-0-0", "Diagram: flowchart LR"), ("read-0-1", "Diagram: sequenceDiagram")] {
            let (role, name, source) = r.told(&format!("diagram-{id}-drawing"));
            assert_eq!((role.as_str(), name.as_str()), ("image", what), "{scene}");
            assert!(source.contains("-->") || source.contains("->>"), "{scene}: the source is what a screen reader can reach: {source:?}");
        }
        for button in ["zoom-out", "zoom-in", "fit", "copy"] {
            assert!(r.has(&format!("diagram-read-0-0-{button}")), "{scene}: {button}");
        }
        assert_eq!(r.told("diagram-read-0-0-fit").1, "Fit to the column", "{scene}");
        assert_eq!(r.told("diagram-read-0-0-copy").1, "Copy source", "{scene}");
    }
}

#[test]
fn what_cannot_be_drawn_is_the_code_block_with_a_muted_line_that_says_why() {
    for scene in ["change-read-diagram-bad", "next-read-diagram-bad"] {
        let r = render(scene, "dark", "1280x800", None, "2");
        for i in 0..2 {
            let (note, source) = (r.rect(&format!("diagram-read-2-{i}-note")), r.rect(&format!("diagram-read-2-{i}-source")));
            assert_eq!(r.text(&format!("diagram-read-2-{i}-note")), "Could not draw this diagram", "{scene}");
            assert!(note[1] + note[3] <= source[1] && source[3] > 20.0, "{scene}: the line is over the code block: {note:?} {source:?}");
            let (_, _, why) = r.told(&format!("diagram-read-2-{i}-note"));
            assert!(why.contains("not a kind of diagram") || why.contains("does not read"), "{scene}: the reason is in the line's tooltip: {why:?}");
        }
        assert_eq!(r.color("diagram-read-2-0-note"), r.color("diagram-read-2-2-caption"), "{scene}: the line is in the muted text colour, as the head of a diagram is");
        assert!(r.has("diagram-read-2-2-drawing") && !r.has("diagram-read-2-2-note"), "{scene}: the third block is a diagram and is drawn");
    }
}

#[test]
fn a_source_over_the_size_cap_and_the_diagrams_past_the_count_cap_are_left_as_code() {
    for scene in ["change-read-diagram-cap", "next-read-diagram-cap"] {
        let r = render(scene, "dark", "1280x800", None, "2");
        assert!(r.has("diagram-read-3-0-note") && r.has("diagram-read-3-0-source") && !r.has("diagram-read-3-0-drawing"), "{scene}");
        let (_, _, why) = r.told("diagram-read-3-0-note");
        assert!(why.contains("20 KB"), "{scene}: {why:?}");
    }
    for scene in ["change-read-diagram-many", "next-read-diagram-many"] {
        let r = render(scene, "dark", "1280x800", None, "2");
        // The page is scrolled to its top: the cards that are in the window are in the tree (the rest are off the page's visible rows only by position).
        for i in 0..6 {
            assert!(r.has(&format!("diagram-read-4-{i}-drawing")), "{scene}: diagram {i} is drawn");
        }
        assert!(r.has("diagram-read-4-6-note") && r.has("diagram-read-4-6-source") && !r.has("diagram-read-4-6-drawing"), "{scene}: the seventh is not");
        assert!(r.told("diagram-read-4-6-note").2.contains("first 6"), "{scene}");
    }
}

#[test]
fn the_overview_description_draws_its_diagrams_in_the_prose_measure() {
    let scroll = r#"[{"t":0.3,"type":"wheel","key":"overview-scroll","dx":0,"dy":-700}]"#;
    for (scene, widest) in [("change-overview-diagram", 640.0), ("next-overview-diagram", 664.0)] {
        let r = render(scene, "dark", "1280x800", Some(scroll), "2");
        let (a, b) = (r.rect("diagram-overview-0"), r.rect("diagram-overview-1"));
        assert!(a[2] <= widest + 0.5 && a[2] == b[2], "{scene}: at most the measure ({widest}): {a:?}");
        assert!(a[2] <= r.rect("overview-markdown-1")[2] + 0.5, "{scene}: and the prose's own width: {a:?}");
        assert!(r.told("diagram-overview-0-drawing").1.starts_with("Diagram: flowchart") && r.told("diagram-overview-1-drawing").1 == "Diagram: sequenceDiagram", "{scene}");
        assert_eq!(r.text("diagram-overview-2-note"), "Could not draw this diagram", "{scene}");
        assert!(r.has("diagram-overview-2-source"), "{scene}: the block that is not a diagram is the code block");
        assert!(r.has("overview-markdown-0") && r.has("overview-markdown-1") && r.has("overview-markdown-2") && !r.has("overview-markdown-3"), "{scene}: the Markdown before, between and after the diagrams");
    }
}

#[test]
fn the_buttons_zoom_about_the_middle_and_fit_goes_back_to_the_start() {
    let id = "read-1-0";
    let press = |keys: &[&str]| {
        let events: Vec<String> = keys.iter().enumerate().map(|(i, k)| format!(r#"{{"t":{},"type":"tap","key":"diagram-{id}-{k}"}}"#, 0.3 + 0.3 * i as f64)).collect();
        format!("[{}]", events.join(","))
    };
    for scene in ["change-read-diagram-wide", "next-read-diagram-wide"] {
        let start = render(scene, "dark", "1280x800", None, "2");
        let size = start.rect(&format!("diagram-{id}-drawing"));
        assert!(start.rect(&format!("diagram-{id}-sheet"))[2] > start.rect(&format!("diagram-{id}-pan"))[2], "{scene}: the sequence diagram is wider than the column, so it scrolls");
        let one = render(scene, "dark", "1280x800", Some(&press(&["zoom-in"])), "2");
        let ratio = one.rect(&format!("diagram-{id}-drawing"))[2] / size[2];
        assert!((ratio - 1.25).abs() < 0.01, "{scene}: one press is a step of 1.25, not {ratio}");
        let back = render(scene, "dark", "1280x800", Some(&press(&["zoom-in", "zoom-out"])), "2");
        assert!((back.rect(&format!("diagram-{id}-drawing"))[2] - size[2]).abs() < 0.5, "{scene}: out undoes in");
        let most = render(scene, "dark", "1280x800", Some(&press(&["zoom-in"; 8])), "2.5");
        assert!((most.rect(&format!("diagram-{id}-drawing"))[2] / size[2] - 4.0).abs() < 0.01, "{scene}: the zoom stops at 4");
        let least = render(scene, "dark", "1280x800", Some(&press(&["zoom-out"; 6])), "2.5");
        assert!((least.rect(&format!("diagram-{id}-drawing"))[2] / size[2] - 0.5).abs() < 0.01, "{scene}: and at a half");
        // The sheet is as high as the drawing at its zoom, up to the viewport's limit; the card is that and its head.
        assert!(most.rect(&format!("diagram-{id}-pan"))[3] <= 480.5, "{scene}: the viewport is at most 480 high");
        let fitted = render(scene, "dark", "1280x800", Some(&format!(r#"[{{"t":0.3,"type":"tap","key":"diagram-{id}-zoom-in"}},{{"t":0.6,"type":"tap","key":"diagram-{id}-zoom-in"}},{{"t":1.0,"type":"drag","key":"diagram-{id}-sheet","dx":-150,"dur":0.2}},{{"t":1.6,"type":"tap","key":"diagram-{id}-fit"}}]"#)), "2.5");
        assert!((fitted.rect(&format!("diagram-{id}-drawing"))[2] - size[2]).abs() < 0.5, "{scene}: fit is the size it was laid out at");
        assert_eq!(fitted.scrolled(id), [0.0, 0.0], "{scene}: and at the start");
    }
}

#[test]
fn a_pinch_zooms_about_the_pointer_and_the_wheel_and_a_drag_pan() {
    let id = "read-1-0";
    let scene = "change-read-diagram-wide";
    let start = render(scene, "dark", "1280x800", None, "2");
    assert_eq!(start.scrolled(id), [0.0, 0.0]);
    let size = start.rect(&format!("diagram-{id}-drawing"));
    let pinched = render(scene, "dark", "1280x800", Some(&format!(r#"[{{"t":0.3,"type":"magnify","key":"diagram-{id}-pan","delta":0.5,"phase":"began"}}]"#)), "2");
    let ratio = pinched.rect(&format!("diagram-{id}-drawing"))[2] / size[2];
    assert!((ratio - 1.5).abs() < 0.01, "a pinch of 0.5 is a half more: {ratio}");
    // The point under the pointer stays under it: the pointer is at the middle of the viewport (the key's centre), so what is at its middle is scrolled to.
    let pan = pinched.rect(&format!("diagram-{id}-pan"));
    let middle = pan[2] / 2.0;
    let before = (middle - 12.0) / 1.0;
    let after = (middle + pinched.scrolled(id)[0] - 12.0) / 1.5;
    assert!((before - after).abs() < 2.0, "the point of the drawing at the pointer is the same after: {before} {after}");
    let wheeled = render(scene, "dark", "1280x800", Some(&format!(r#"[{{"t":0.3,"type":"wheel","key":"diagram-{id}-pan","dx":-120,"dy":0}}]"#)), "2");
    assert!((wheeled.scrolled(id)[0] - 120.0).abs() < 1.0, "a wheel that moves the content 120 left scrolls the viewport 120: {:?}", wheeled.scrolled(id));
    let dragged = render(scene, "dark", "1280x800", Some(&format!(r#"[{{"t":0.3,"type":"drag","key":"diagram-{id}-sheet","dx":-200,"dur":0.2}}]"#)), "2");
    assert!((dragged.scrolled(id)[0] - 200.0).abs() < 2.0, "dragging the background 200 left scrolls 200: {:?}", dragged.scrolled(id));
    // At the far end it stops: the viewport cannot scroll past the drawing.
    let far = render(scene, "dark", "1280x800", Some(&format!(r#"[{{"t":0.3,"type":"drag","key":"diagram-{id}-sheet","dx":-900,"dur":0.2}}]"#)), "2");
    let (sheet, pan) = (far.rect(&format!("diagram-{id}-sheet")), far.rect(&format!("diagram-{id}-pan")));
    assert!((sheet[0] + sheet[2] - (pan[0] + pan[2])).abs() < 1.0, "the far edge of the sheet stops at the viewport's: {sheet:?} {pan:?}");
}

#[test]
fn the_copy_button_says_what_it_copied() {
    for scene in [CLASSIC, NEXT] {
        let r = render(scene, "dark", "1280x800", Some(r#"[{"t":0.3,"type":"tap","key":"diagram-read-0-0-copy"}]"#), "1.5");
        let all: String = r.elements.iter().filter_map(|e| e["text"].as_str()).collect::<Vec<_>>().join("\n");
        assert!(all.contains("Diagram source copied"), "{scene}: a toast says so");
    }
}

#[test]
fn the_diagram_is_drawn_in_the_colours_of_the_theme() {
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for theme in ["dark", "light", "dracula", "nord:light"] {
        let r = render("change-read-diagram-bad", theme, "1280x800", None, "2");
        let (card, node) = (r.rect("diagram-read-2-2"), r.rect("n:Ok"));
        // The card's surface is what the tree says its fill is, and the picture has it there.
        let surface = rgb(&r.fill("diagram-read-2-2"));
        assert_eq!(r.at(card[0] + card[2] - 20.0, card[1] + card[3] - 8.0), surface, "{theme}: the card's own colour");
        // The words of a node are in the page's text colour, and the muted head of the card in the muted one the fallback line has.
        assert_eq!(rgb(&r.color("n:Ok.t0")), rgb(&r.color("read-title")), "{theme}: a node's words are in the text colour");
        assert_ne!(rgb(&r.color("diagram-read-2-2-caption")), rgb(&r.color("read-title")), "{theme}: the head is quieter than the words");
        // A node is drawn: its outline is not the surface (its fill may be, in a light theme).
        let outline = (0..16).map(|i| r.at(node[0] + f64::from(i) * 0.5, node[1] + node[3] / 2.0)).find(|p| *p != surface).unwrap_or_else(|| panic!("{theme}: the node has an edge"));
        seen.push((theme.to_owned(), surface, outline));
    }
    let surfaces: std::collections::HashSet<_> = seen.iter().map(|(_, s, _)| s.clone()).collect();
    let outlines: std::collections::HashSet<_> = seen.iter().map(|(_, _, o)| o.clone()).collect();
    assert!(surfaces.len() >= 3 && outlines.len() >= 3, "dark, light and a colour theme are three looks: {seen:?}");
}

#[test]
fn a_note_in_a_sequence_diagram_is_not_the_yellow_that_is_for_caveats() {
    for theme in ["dark", "light", "dracula"] {
        let r = render(NEXT, theme, "1280x800", None, "2");
        let card = r.rect("diagram-read-0-1");
        assert!(card[1] + card[3] <= 800.0, "{theme}: the whole card is in the window, so the scan is of all of it");
        let (x0, y0, x1, y1) = ((card[0] * r.scale) as usize, (card[1] * r.scale) as usize, ((card[0] + card[2]) * r.scale) as usize, (((card[1] + card[3]) * r.scale) as usize).min(r.pixels.len() / 4 / r.width as usize));
        let mut yellow = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * r.width as usize + x) * 4;
                let [red, green, blue] = [i32::from(r.pixels[i]), i32::from(r.pixels[i + 1]), i32::from(r.pixels[i + 2])];
                if red - blue > 14 && green - blue > 8 && red + 4 >= green {
                    yellow += 1;
                }
            }
        }
        assert_eq!(yellow, 0, "{theme}: no amber pixel in the diagram (the note over the Read page and the Index is drawn)");
        assert!(r.has("diagram-read-0-1-drawing"));
    }
}
