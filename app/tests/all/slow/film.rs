//! A film of a pose (`scripts/look.sh --film`) is the pose drawn at times after its last input, on the run's own clock: the same frame twice is the same bytes (a film that changed between two
//! runs would show a person a fade that was the machine's).

use crate::common;

fn frame(name: &str, after_ms: &str) -> Vec<u8> {
    let tmp = common::tmp::Tmp::new(&format!("film-{after_ms}"));
    let png = tmp.join(format!("{name}.png"));
    common::run("split", "dark", &[&"--pose", &"split@header-hover", &"--pose-after", &after_ms, &"--snap", &png]);
    common::read_png(&png).2
}

#[test]
fn the_same_film_frame_twice_is_the_same_bytes() {
    let (first, again) = (frame("a", "50"), frame("b", "50"));
    assert!(first == again, "the same pose at the same time after its last input drew two different frames");
}
