//! The `next` Walkthrough, read back from a picture: what is only in the pixels (the callout's fill and its missing outline, the filled play button, the wash
//! on the lines the narration has reached). The real binary draws a scene headless, with `--tree` (where things are) and `--snap` (the picture at scale 2);
//! each test samples the pixels at what the tree says.

use serde_json::Value;

mod common;

struct Render {
    elements: Vec<Value>,
    width: u32,
    pixels: Vec<u8>,
    scale: f64,
}

fn render(scene: &str, theme: &str, size: &str, script: Option<&str>, at: &str) -> Render {
    let tmp = common::tmp::Tmp::new(&format!("nw-{scene}-{theme}"));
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
    Render { elements: json["elements"].as_array().unwrap().clone(), width, pixels, scale: json["scale"].as_f64().unwrap_or(1.0).max(1.0).max(width as f64 / wide) }
}

impl Render {
    fn rect(&self, key: &str) -> [f64; 4] {
        let e = self.elements.iter().find(|e| e["key"] == key).unwrap_or_else(|| panic!("no element {key:?}"));
        let r = e["rect"].as_array().unwrap();
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    fn at(&self, x: f64, y: f64) -> [u8; 3] {
        let (px, py) = ((x * self.scale) as usize, (y * self.scale) as usize);
        let i = (py * self.width as usize + px) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }
}

fn hex(h: u32) -> [u8; 3] {
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(y)).powi(2)).sum::<f64>().sqrt()
}

/// OpenCode's `bg_base` and `layer1`, as the pictures of its own app measure them (STUDY 2.4).
const BASE: [(&str, u32, u32); 2] = [("dark", 0x161616, 0x242424), ("light", 0xffffff, 0xfafafa)];

#[test]
fn the_look_closely_callout_is_a_layer1_fill_with_no_outline_in_both_themes() {
    for (theme, base, layer1) in BASE {
        let shot = render("next-read-look", theme, "1280x800", None, "2");
        let r = shot.rect("read-look");
        // Inside, away from the words: the second layer.
        let inside = shot.at(r[0] + r[2] - 12.0, r[1] + r[3] / 2.0);
        assert!(distance(inside, hex(layer1)) <= 3.0, "{theme}: {inside:?} against {layer1:#08x}");
        // The edge row of the box is its fill too: a hairline in another colour would be an outline.
        let top = shot.at(r[0] + r[2] / 2.0 + 40.0, r[1] + 0.25);
        let left = shot.at(r[0] + 0.25, r[1] + r[3] / 2.0);
        for (what, got) in [("top", top), ("left", left)] {
            assert!(distance(got, hex(layer1)) <= 4.0, "{theme}: the {what} edge is {got:?}, not the fill {layer1:#08x}: an outline");
        }
        // And outside it, the page.
        let outside = shot.at(r[0] - 6.0, r[1] + r[3] / 2.0);
        assert!(distance(outside, hex(base)) <= 3.0, "{theme}: {outside:?} against {base:#08x}");
    }
}

#[test]
fn the_play_button_is_the_one_filled_control_of_the_capsule_in_both_themes() {
    for (theme, _, layer1) in BASE {
        let shot = render("next-walk", theme, "1280x800", None, "2");
        let capsule = shot.rect("walk-transport");
        let play = shot.rect("walk-play");
        // The capsule's own fill, between the time and the speed.
        let fill = shot.at(capsule[0] + 4.0, capsule[1] + capsule[3] / 2.0);
        let button = shot.at(play[0] + 3.0, play[1] + play[3] / 2.0);
        assert!(distance(button, fill) >= 40.0, "{theme}: the play button {button:?} stands out from the capsule {fill:?}");
        let speed = shot.rect("walk-speed");
        let ghost = shot.at(speed[0] + 1.0, speed[1] + speed[3] - 1.0);
        assert!(distance(ghost, fill) <= 6.0, "{theme}: the speed menu is a ghost control, no fill: {ghost:?} against {fill:?}");
        let _ = layer1;
    }
}

#[test]
fn the_lines_the_narration_has_reached_are_washed_and_the_ones_it_has_not_are_as_they_were() {
    for theme in ["dark", "light"] {
        let rest = render("next-walk-rich", theme, "1280x800", None, "2");
        let playing = render("next-walk-rich", theme, "1280x800", Some(r#"[{"t":0.2,"type":"key","name":"p"}]"#), "12");
        // The lit run is a changed line of the second excerpt at this moment of the step; the first excerpt's lines are not.
        let lit = ["df1.n31", "df1.n30", "df1.o30"].iter().map(|k| (*k, distance(rest.at(rest.rect(k)[0] + rest.rect(k)[2] - 10.0, rest.rect(k)[1] + 10.0), playing.at(playing.rect(k)[0] + playing.rect(k)[2] - 10.0, playing.rect(k)[1] + 10.0)))).fold(0.0_f64, |m, (_, d)| m.max(d));
        assert!(lit >= 6.0, "{theme}: a line of the second excerpt is washed while it plays ({lit})");
        let first = distance(rest.at(rest.rect("df0.n41")[0] + rest.rect("df0.n41")[2] - 10.0, rest.rect("df0.n41")[1] + 10.0), playing.at(playing.rect("df0.n41")[0] + playing.rect("df0.n41")[2] - 10.0, playing.rect("df0.n41")[1] + 10.0));
        assert!(first <= 3.0, "{theme}: a line the narration has not reached is not washed ({first})");
    }
}
