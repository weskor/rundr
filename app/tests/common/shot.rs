//! A headless render read back: the pixels, the element tree of the same frame and what the run said on stderr, for the tests that look at the window as it is drawn.

use serde_json::{Value, json};

/// A headless render: its pixels, the element tree of the same frame and what the run said on stderr.
pub struct Shot {
    pub width: usize,
    pub pixels: Vec<u8>,
    pub elements: Vec<Value>,
    /// The cursor's cell (`imeArea`): `[x, y, w, h]` in points.
    pub cursor: Option<[f64; 4]>,
    pub scale: f64,
    pub stderr: String,
}

impl Shot {
    pub fn find(&self, key: &str) -> Option<&Value> {
        self.elements.iter().find(|e| e["key"] == key)
    }

    pub fn key(&self, key: &str) -> &Value {
        self.find(key).unwrap_or_else(|| panic!("no element keyed {key}"))
    }

    pub fn has(&self, key: &str) -> bool {
        self.find(key).is_some()
    }

    pub fn rect_of(e: &Value) -> [f64; 4] {
        let r = &e["rect"];
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap(), r[3].as_f64().unwrap()]
    }

    pub fn rect(&self, key: &str) -> [f64; 4] {
        Self::rect_of(self.key(key))
    }

    /// The elements whose path runs through the element keyed `key`.
    pub fn within(&self, key: &str) -> Vec<&Value> {
        self.elements.iter().filter(|e| e["path"].as_str().is_some_and(|p| super::within(p, key))).collect()
    }

    /// The text of every text run inside the element keyed `key`.
    pub fn words(&self, key: &str) -> String {
        self.within(key).iter().filter_map(|e| e["text"].as_str()).collect::<Vec<_>>().join(" ")
    }

    /// How many non-empty text runs inside the element keyed `key` are drawn at rest: none of them, nor any element above it in the tree, is at an opacity under 0.05.
    pub fn visible_runs(&self, key: &str) -> usize {
        let opacity: std::collections::HashMap<&str, f64> = self.elements.iter().filter_map(|e| Some((e["path"].as_str()?, e["opacity"].as_f64().unwrap_or(1.0)))).collect();
        let shown = |path: &str| path.match_indices('/').map(|(i, _)| &path[..i]).chain([path]).all(|p| opacity.get(p).is_none_or(|o| *o >= 0.05));
        self.within(key).iter().filter(|e| e["text"].as_str().is_some_and(|t| !t.is_empty()) && shown(e["path"].as_str().unwrap_or_default())).count()
    }

    /// The pixel at `(x, y)` of the frame, as RGB.
    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The number after `label` in the run's output (`animating frames 12`).
    pub fn after(&self, label: &str) -> u32 {
        let at = self.stderr.find(label).unwrap_or_else(|| panic!("no {label:?} in\n{}", self.stderr)) + label.len();
        self.stderr[at..].split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number after {label:?}"))
    }
}

/// `scene` at `size` under `theme`, with `script` run on it and the frame taken at `at` seconds.
pub fn shot(scene: &str, theme: &str, size: &str, script: &Value, at: f64) -> Shot {
    let dir = super::tmp::Tmp::new("shot");
    let (png, tree, events) = (dir.join("shot.png"), dir.join("tree.json"), dir.join("events.json"));
    std::fs::write(&events, script.to_string()).unwrap();
    let at = at.to_string();
    let stderr = super::run(scene, theme, &[&"--snap", &png, &"--tree", &tree, &"--size", &size, &"--script", &events, &"--at", &at]);
    let (width, _, pixels) = super::read_png(&png);
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&tree).unwrap()).unwrap();
    let cursor = t["imeArea"].as_array().and_then(|r| Some([r[0].as_f64()?, r[1].as_f64()?, r[2].as_f64()?, r[3].as_f64()?]));
    Shot { width: width as usize, pixels, elements: t["elements"].as_array().cloned().unwrap_or_default(), cursor, scale: t["scale"].as_f64().unwrap_or(2.0), stderr }
}

/// `scene` as it is at rest after two seconds.
pub fn plain(scene: &str, theme: &str, size: &str) -> Shot {
    shot(scene, theme, size, &json!([]), 2.0)
}
