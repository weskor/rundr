//! The chip's width rule: the title keeps its room first; the chip shortens, then goes.

use crate::view::{Form, form};
use rundr_ui::pane::{TITLE_MIN, chip_room};

const FULL: f32 = 110.0;
const SHORT: f32 = 60.0;

#[test]
fn the_chip_shortens_and_then_goes_as_the_room_shrinks() {
    let table: &[(Option<f32>, Form)] = &[
        (None, Form::Full),
        (Some(500.0), Form::Full),
        (Some(FULL), Form::Full),
        (Some(FULL - 0.5), Form::Short),
        (Some(SHORT), Form::Short),
        (Some(SHORT - 0.5), Form::Hidden),
        (Some(0.0), Form::Hidden),
        (Some(-20.0), Form::Hidden),
    ];
    for (room, want) in table {
        assert_eq!(form(*room, FULL, SHORT), *want, "room {room:?}");
    }
}

#[test]
fn a_chip_never_takes_the_room_the_title_keeps() {
    let actions = 4.0 * 24.0;
    // Whatever the pane's width, a chip that is drawn leaves the title its minimum: the rest of the header (padding 2*8, lead 16, actions, four gaps of 6 with the chip's) plus chip and title minimum fit.
    for width in (100..900).step_by(10).map(|w| w as f32) {
        let room = chip_room(width, actions);
        for (full, short) in [(FULL, SHORT), (150.0, 70.0)] {
            let chip = match form(Some(room), full, short) {
                Form::Full => full,
                Form::Short => short,
                Form::Hidden => continue,
            };
            let title = width - 16.0 - 16.0 - actions - chip - 3.0 * 6.0;
            assert!(title >= TITLE_MIN - 0.01, "width {width}: the title is left {title}");
        }
    }
}
