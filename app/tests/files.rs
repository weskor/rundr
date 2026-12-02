//! The Files pane, read back from a picture: what is only in the pixels (the ink of git's letters and of a changed file's name, the selection of lines, the
//! checkerboard under a picture) and not in the element tree. The real binary draws a scene headless, with `--tree` (where things are) and `--snap` (the picture
//! at scale 2); each test samples the pixels at what the tree says. Flat fills are exact on any machine, so the colours are compared with a tolerance of a few
//! levels, and "closer to" between colours that are tens of levels apart.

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
    let tmp = common::tmp::Tmp::new(&format!("files-{scene}-{theme}"));
    let (tree, shot) = (tmp.join("tree.json"), tmp.join("shot.png"));
    let args: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--size", &"1280x800", &"--scale", &"2", &"--at", &"3", &"--tree", &tree, &"--snap", &shot];
    common::run(scene, theme, &args);
    let json: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let (width, _, pixels) = common::read_png(&shot);
    Render { elements: json["elements"].as_array().unwrap().clone(), width, pixels, scale: json["scale"].as_f64().unwrap_or(1.0).max(1.0).max(f64::from(width) / 1280.0) }
}

impl Render {
    /// The rect `[x, y, w, h]` of the first element keyed `key` whose path passes through `within` (any, when empty).
    fn rect_in(&self, key: &str, within: &str) -> [f64; 4] {
        let e = self.elements.iter().find(|e| e["key"] == key && e["path"].as_str().is_some_and(|p| p.contains(within))).unwrap_or_else(|| panic!("no element {key:?} in {within:?}"));
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    fn rect(&self, key: &str) -> [f64; 4] {
        self.rect_in(key, "")
    }

    /// The colour of the pixel at (`x`, `y`) points.
    fn at(&self, x: f64, y: f64) -> [u8; 3] {
        let (px, py) = ((x * self.scale) as usize, (y * self.scale) as usize);
        let i = (py * self.width as usize + px) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The ink of the text in `rect`: of its pixels, the one furthest from `ground` (antialiasing only ever blends it towards the ground).
    fn ink(&self, rect: [f64; 4], ground: [u8; 3]) -> [u8; 3] {
        let mut best = (0.0, ground);
        let (mut y, bottom) = (rect[1], rect[1] + rect[3]);
        while y < bottom {
            let mut x = rect[0];
            while x < rect[0] + rect[2] {
                let c = self.at(x, y);
                let d = distance(c, ground);
                if d > best.0 {
                    best = (d, c);
                }
                x += 0.5;
            }
            y += 0.5;
        }
        best.1
    }
}

fn hex(h: u32) -> [u8; 3] {
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(y)).powi(2)).sum::<f64>().sqrt()
}

/// The tree's own ground (`bg_base`): the pixel at a row's far left, where nothing is drawn.
fn ground(r: &Render) -> [u8; 3] {
    let tree = r.rect("files-tree-col");
    r.at(tree[0] + 2.0, tree[1] + 300.0)
}

#[test]
fn a_letter_is_in_the_ink_of_its_kind_and_a_changed_file_s_name_is_in_the_text_ink_in_both_themes() {
    for theme in ["dark", "light"] {
        let r = render("files-tree", theme);
        let bg = ground(&r);
        let letter = |name: &str| r.ink(r.rect_in("letter", &format!("rows/{name}/tail")), bg);
        // Added and untracked are the added ink: green; a modified file's letter is muted: no hue.
        for added in ["#!docs%2Fchangelog.md", "scratch.txt"] {
            let c = letter(added);
            assert!(c[1] > c[0].saturating_add(25) && c[1] > c[2].saturating_add(15), "{theme}: {added}'s letter is green: {c:?}");
        }
        let m = letter("#!src%2Fmain.rs");
        let (hi, lo) = (m.iter().max().unwrap(), m.iter().min().unwrap());
        assert!(hi - lo < 16, "{theme}: M is muted (no hue): {m:?}");
        // A changed file's name is in the text ink; one that did not change is in the muted one, which is nearer the ground.
        let name = |row: &str| r.ink(r.rect_in("label", &format!("rows/{row}/label")), bg);
        let (changed, plain) = (name("#!src%2Fmain.rs"), name("#!src%2Flib.rs"));
        assert!(distance(changed, bg) > distance(plain, bg) + 20.0, "{theme}: changed {changed:?}, plain {plain:?}, ground {bg:?}");
        // A folder with a change under it has a dot where a letter would be, in the muted ink and not the ground.
        let dot = r.rect_in("files-dirty", "rows/src/tail");
        let centre = r.at(dot[0] + dot[2] / 2.0, dot[1] + dot[3] / 2.0);
        assert!(distance(centre, bg) > 40.0, "{theme}: the dot is drawn: {centre:?} on {bg:?}");
    }
}

#[test]
fn the_selected_lines_are_the_changes_view_s_selection_wash_in_both_themes() {
    for (theme, code, selection) in [("dark", 0x151515, 0x1d2342), ("light", 0xfcfcfc, 0xd6dcfb)] {
        let r = render("files-code", theme);
        let tolerance = 5.0;
        // The marked line (12: the one the keys are on) is the wash and a little more; the others of the selection are the wash.
        for line in [13, 14] {
            let row = r.rect(&format!("cl{line}"));
            let c = r.at(row[0] + 600.0, row[1] + row[3] / 2.0);
            assert!(distance(c, hex(selection)) < tolerance, "{theme}: line {line} is the selection: {c:?}");
        }
        let marked = {
            let row = r.rect("cl12");
            r.at(row[0] + 600.0, row[1] + row[3] / 2.0)
        };
        assert!(distance(marked, hex(code)) > distance(hex(selection), hex(code)), "{theme}: the marked line is washed at least as much as the selection: {marked:?}");
        for line in [11, 15] {
            let row = r.rect(&format!("cl{line}"));
            let c = r.at(row[0] + 600.0, row[1] + row[3] / 2.0);
            assert!(distance(c, hex(code)) < tolerance, "{theme}: line {line} is the plain code ground: {c:?}");
        }
    }
}

#[test]
fn a_picture_is_drawn_on_its_checkerboard_and_not_beside_it() {
    for theme in ["dark", "light"] {
        let r = render("files-image", theme);
        let board = r.rect("files-checker");
        let media = r.rect("artifact-media");
        assert_eq!(board, media, "{theme}: the picture is on the checkerboard, not beside it");
        // The corners of the logo are transparent: the board shows through, as two colours that alternate by 8 pt.
        let (a, b) = (r.at(board[0] + 2.0, board[1] + 2.0), r.at(board[0] + 10.0, board[1] + 2.0));
        let (c, d) = (r.at(board[0] + 2.0, board[1] + 10.0), r.at(board[0] + 10.0, board[1] + 10.0));
        assert!(distance(a, b) > 3.0, "{theme}: neighbouring squares differ: {a:?} {b:?}");
        assert!(distance(a, d) < 2.0 && distance(b, c) < 2.0, "{theme}: and alternate: {a:?} {b:?} {c:?} {d:?}");
        // The middle of the logo is the picture's own pixels, well away from both squares.
        let m = r.at(board[0] + board[2] * 110.0 / 160.0, board[1] + board[3] / 2.0);
        assert!(distance(m, a) > 60.0 && distance(m, b) > 60.0, "{theme}: the picture is drawn: {m:?}");
    }
}

#[test]
fn every_scene_of_the_pane_draws_in_both_themes() {
    // What the proof script draws: each scene runs headless to a picture and a tree without a panic, and has the pane's card in it.
    let scenes = ["files-tree", "files-code", "files-markdown", "files-mermaid", "files-image", "files-svg", "files-csv", "files-tsv", "files-json", "files-tabs", "files-binary", "files-deleted", "files-remote"];
    for theme in ["dark", "light"] {
        for scene in scenes {
            let r = render(scene, theme);
            let has = |key: &str| r.elements.iter().any(|e| e["key"] == key);
            assert!(has("files-card") || scene == "files-remote", "{scene} {theme}: the pane's card");
            assert!(has("titlebar-files") || has("t-rundr:files"), "{scene} {theme}: the Files tab or its button is in the strip");
        }
    }
}

#[test]
fn the_words_a_search_found_are_lit_in_the_results_in_both_themes() {
    // The wash behind the matched words was a tone of the dialog's own surface: nothing in the picture said which words had matched.
    for theme in ["dark", "light"] {
        let r = render("tools-find", theme);
        let line = r
            .elements
            .iter()
            .find(|e| e["key"] == "text" && e["text"].as_str() == Some("# Notes") && e["path"].as_str().is_some_and(|p| p.contains("find-row-")))
            .unwrap_or_else(|| panic!("{theme}: no result row for `# Notes`"));
        let rect: Vec<f64> = line["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        // The row's own ground is at the far end of the line, past the words. Along the top of the line box, above the glyphs, only the wash differs from it.
        let ground = r.at(rect[0] + rect[2] - 3.0, rect[1] + 1.0);
        let mut runs: Vec<(f64, f64)> = Vec::new();
        let (mut from, mut x) = (None, rect[0]);
        while x < rect[0] + rect[2] {
            let lit = distance(r.at(x, rect[1] + 1.0), ground) > 12.0;
            match (lit, from) {
                (true, None) => from = Some(x),
                (false, Some(start)) => {
                    runs.push((start, x));
                    from = None;
                }
                _ => {}
            }
            x += 0.5;
        }
        assert_eq!(runs.len(), 1, "{theme}: one lit run along the line, the word that matched: {runs:?} (ground {ground:?})");
        let width = runs[0].1 - runs[0].0;
        assert!((26.0..=50.0).contains(&width), "{theme}: `Notes` is five characters of 7.2 pt: {width}");
    }
}
