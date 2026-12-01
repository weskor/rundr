//! The Agents sidebar's sub-agent marks, through the real binary headless: the colour of each status dot as drawn (a pixel of the snapshot) is the
//! one the element tree reports for it, in both themes, and the three states are three colours.

use serde_json::Value;

mod common;

const SCALE: f64 = 2.0;

fn colour(hex: &str) -> [u8; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap();
    [(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8]
}

/// `(filled colour the tree reports, pixel at its centre)` of the status dot inside sub-agent `sub`'s mark.
fn dot(scene: &str, theme: &str, subs: &[&str]) -> Vec<([u8; 3], [u8; 3])> {
    let dir = common::tmp::Tmp::new(&format!("agents-{scene}-{theme}"));
    let (tree, png) = (dir.join("tree.json"), dir.join("frame.png"));
    common::run_with(scene, theme, &[&"--tree", &tree, &"--snap", &png], &[]);
    let tree: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let (w, _, rgba) = common::read_png(&png);
    subs.iter()
        .map(|sub| {
            let marker = format!("/sub-mark-{sub}/");
            let e = tree["elements"].as_array().unwrap().iter().find(|e| e["key"] == "mcp-status-dot" && e["path"].as_str().is_some_and(|p| p.contains(&marker))).unwrap_or_else(|| panic!("{scene} {theme}: no dot for {sub}"));
            let r: Vec<f64> = e["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let (x, y) = (((r[0] + r[2] / 2.0) * SCALE) as usize, ((r[1] + r[3] / 2.0) * SCALE) as usize);
            let at = (y * w as usize + x) * 4;
            (colour(e["fill"].as_str().unwrap()), [rgba[at], rgba[at + 1], rgba[at + 2]])
        })
        .collect()
}

#[test]
fn the_done_failed_and_waiting_dots_are_drawn_in_the_colour_of_their_state_in_both_themes() {
    for theme in ["dark", "light"] {
        let got = dot("agents-open", theme, &["t12", "t13", "t21"]);
        for (what, (fill, pixel)) in ["done", "failed", "waiting"].iter().zip(&got) {
            assert!(fill.iter().zip(pixel).all(|(a, b)| a.abs_diff(*b) <= 2), "{theme} {what}: the dot is drawn {pixel:?}, its element says {fill:?}");
        }
        assert!(got[0].1 != got[1].1 && got[1].1 != got[2].1 && got[0].1 != got[2].1, "{theme}: three states, three colours: {got:?}");
        let [green, red, amber] = [got[0].1, got[1].1, got[2].1];
        assert!(green[1] > green[0] && green[1] > green[2], "{theme}: done is green {green:?}");
        assert!(red[0] > red[1] && red[0] > red[2], "{theme}: failed is red {red:?}");
        assert!(amber[0] > amber[2] && amber[1] > amber[2], "{theme}: waiting is amber {amber:?}");
    }
}
