//! The input scripts of the stress scenes' workloads (`rundr --scene NAME --print-workload`): pure functions of the number of frames, JSON events for rune's headless run (`--script`), at 120 frames a second.

use serde_json::{Value, json};

/// The time of frame `k` at 120 frames a second, a hair early so the event is in that frame and not the next.
fn at(k: usize) -> f64 {
    (k as f64 / 120.0 - 1e-6).max(0.0)
}

fn script(events: Vec<Value>) -> String {
    Value::Array(events).to_string()
}

/// Scrolling a long page: the wheel at every frame, a held `ctrl-d` (half a page) at every fifth, and back up after a hundred frames.
pub fn scroll_script(frames: usize) -> String {
    script((1..frames).map(|k| {
        let up = (k / 100) % 2 == 1;
        if k % 5 == 0 { json!({ "t": at(k), "type": "key", "name": if up { "u" } else { "d" }, "ctrl": true, "repeat": true }) } else { json!({ "t": at(k), "type": "wheel", "x": 760, "y": 420, "dy": if up { 96 } else { -96 } }) }
    }).collect())
}

/// A scroller, by its key: the wheel at every frame, down, then up.
pub fn wheel_script(frames: usize, key: &str) -> String {
    script((1..frames).map(|k| json!({ "t": at(k), "type": "wheel", "key": key, "dy": if (k / 100) % 2 == 1 { 96 } else { -96 } })).collect())
}

/// Typing `typed` a character a frame, then deleting it, over and over (after `first` frames, and a tap on `focus` where the field has to be given the keyboard).
pub fn typing_script(frames: usize, typed: &str, first: usize, focus: Option<&str>) -> String {
    let mut events: Vec<Value> = focus.map(|key| json!({ "t": 0.0, "type": "tap", "key": key })).into_iter().collect();
    let n = typed.len();
    let mut k = first;
    while k + 2 * n < frames {
        events.extend(typed.chars().enumerate().map(|(i, c)| json!({ "t": at(k + i), "type": "type", "text": c.to_string() })));
        events.extend((0..n).map(|i| json!({ "t": at(k + n + i), "type": "key", "name": "Backspace" })));
        k += 2 * n + 2;
    }
    script(events)
}

/// Reading a long walkthrough: the page scrolls at every frame, and every tenth the step changes, forward and back, so a step with the large diagram is in front half the time.
pub fn read_script(frames: usize) -> String {
    let mut events = Vec::new();
    for k in 1..frames {
        if k % 10 == 0 {
            events.push(json!({ "t": at(k), "type": "key", "name": if (k / 10) % 2 == 1 { "l" } else { "h" } }));
        } else {
            events.push(json!({ "t": at(k), "type": "wheel", "x": 760, "y": 420, "dy": if (k / 60) % 2 == 1 { 64 } else { -64 } }));
        }
    }
    script(events)
}
