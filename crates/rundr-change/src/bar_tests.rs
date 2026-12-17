//! What the bar draws at each width, for the three modes: the order in which things give way, as a table of widths. The widths of the pieces are typical ones (what the window
//! measures of the real words); the table pins the order and the rule that nothing is drawn that does not fit, not a pixel.

use super::*;
use crate::Mode;

const MENU: f32 = 36.0; // `⋯` and the gap before it
/// The switch in its three forms: with counts, in words, as icons.
const SWITCH: [f32; 3] = [340.0, 262.0, 96.0];

/// What does not give way at a panel `width`: the insets, the menu, the switch in the form that width gives it, and the mode's own (`kept`).
fn fixed(width: f32, kept: f32) -> f32 {
    2.0 * PAD + MENU + SWITCH[usize::from(switch_form(width))] + kept
}

fn review() -> (Vec<Part>, f32) {
    let parts = vec![
        Part::new(Id::Source, &[8.0 + 36.0 + 106.0, 8.0 + 36.0]),
        Part::new(Id::Totals, &[8.0 + 64.0, 0.0]),
        Part::new(Id::Nav, &[8.0 + 72.0, 0.0]),
        // The viewed figure in three forms: the position, the words and the count (`review.rs` builds the same three; its last form is the one nothing gives way after).
        Part::new(Id::Index, &[8.0 + 28.0 + 4.0 + 80.0, 8.0 + 80.0, 8.0 + 36.0]),
        Part::new(Id::Counts, &[8.0 + 56.0 + 8.0 + 62.0, 0.0]),
        Part::new(Id::Fold, &[8.0 + 4.0 + 168.0, 8.0 + 4.0 + 80.0, 0.0]),
        Part::new(Id::Layout, &[8.0 + 4.0 + 130.0, 8.0 + 4.0 + 80.0, 0.0]),
        Part::new(Id::Viewed, &[8.0 + 36.0 + 4.0 + 4.0, 8.0 + 36.0, 0.0]),
        Part::new(Id::Request, &[8.0 + 120.0, 0.0]),
    ];
    (parts, 8.0 + 36.0) // the tree toggle
}

fn walkthrough() -> (Vec<Part>, f32) {
    let parts = vec![
        Part::new(Id::Steps, &[8.0 + 112.0, 8.0 + 62.0]),
        Part::new(Id::Arrows, &[8.0 + 56.0, 0.0]),
        Part::new(Id::Speak, &[8.0 + 28.0, 0.0]),
        Part::new(Id::Open, &[8.0 + 120.0, 8.0 + 28.0, 0.0]),
        Part::new(Id::Read, &[8.0 + 80.0, 8.0 + 28.0]),
        Part::new(Id::Request, &[8.0 + 120.0, 0.0]),
    ];
    (parts, 0.0)
}

fn overview() -> (Vec<Part>, f32) {
    (vec![Part::new(Id::Request, &[8.0 + 120.0, 0.0])], 0.0)
}

const ALL: [Id; 17] = [
    Id::Switch,
    Id::Counts,
    Id::Index,
    Id::Totals,
    Id::Hidden,
    Id::Back,
    Id::Source,
    Id::Nav,
    Id::Fold,
    Id::Layout,
    Id::Viewed,
    Id::Steps,
    Id::Arrows,
    Id::Speak,
    Id::Open,
    Id::Read,
    Id::Request,
];

/// The levels that are not 0, as "Id:level", in the order of `ALL`.
fn drawn(plan: Plan) -> String {
    let words: Vec<String> = ALL.iter().filter(|id| plan.level(**id) > 0).map(|id| format!("{id:?}:{}", plan.level(*id))).collect();
    if words.is_empty() { "everything".to_owned() } else { words.join(" ") }
}

fn at(mode: Mode, mode_parts: &(Vec<Part>, f32), width: f32) -> String {
    let (parts, kept) = mode_parts;
    drawn(fit(width, fixed(width, *kept), parts, order(mode)).with(Id::Switch, switch_form(width)))
}

#[test]
fn the_switch_is_a_function_of_the_width_alone_so_a_mode_never_moves_it() {
    for (width, form) in [(0.0, 0), (1920.0, 0), (1280.0, 0), (840.0, 0), (839.0, 1), (700.0, 1), (640.0, 1), (639.0, 2), (480.0, 2), (352.0, 2), (320.0, 2)] {
        assert_eq!(switch_form(width), form, "at {width}");
    }
    // Whatever the mode asks of the rest of the bar, the switch is what the width says.
    for width in [320.0, 352.0, 480.0, 640.0, 840.0, 1280.0] {
        for (mode, mode_parts) in [(Mode::Review, review()), (Mode::Walkthrough, walkthrough()), (Mode::Overview, overview())] {
            let (parts, kept) = &mode_parts;
            let plan = fit(width, fixed(width, *kept), parts, order(mode)).with(Id::Switch, switch_form(width));
            assert_eq!(plan.level(Id::Switch), switch_form(width), "{mode:?} at {width}");
        }
    }
}

#[test]
fn review_gives_the_info_first_then_the_controls_in_the_stated_order() {
    let parts = review();
    // `Switch:n` is the switch's form, which is the width's (above); the rest is what the order has given up to fit what is left.
    for (width, want) in [
        (1600.0, "everything"),
        (1500.0, "Fold:1"),
        (1400.0, "Fold:1 Layout:1"),
        (1280.0, "Fold:1 Layout:1 Viewed:1 Request:1"),
        (1200.0, "Counts:1 Fold:1 Layout:1 Viewed:1 Request:1"),
        (1000.0, "Counts:1 Index:1 Totals:1 Fold:1 Layout:1 Viewed:1 Request:1"),
        (900.0, "Counts:1 Index:1 Totals:1 Fold:2 Layout:1 Viewed:1 Request:1"),
        (760.0, "Switch:1 Counts:1 Index:1 Totals:1 Fold:2 Layout:2 Viewed:1 Request:1"),
        (640.0, "Switch:1 Counts:1 Index:1 Totals:1 Source:1 Fold:2 Layout:2 Viewed:1 Request:1"),
        (480.0, "Switch:2 Counts:1 Index:1 Totals:1 Source:1 Fold:2 Layout:2 Viewed:1 Request:1"),
        (400.0, "Switch:2 Counts:1 Index:1 Totals:1 Source:1 Nav:1 Fold:2 Layout:2 Viewed:2 Request:1"),
        (336.0, "Switch:2 Counts:1 Index:1 Totals:1 Source:1 Nav:1 Fold:2 Layout:2 Viewed:2 Request:1"),
        // The last step: the viewed figure is only its count.
        (320.0, "Switch:2 Counts:1 Index:2 Totals:1 Source:1 Nav:1 Fold:2 Layout:2 Viewed:2 Request:1"),
    ] {
        assert_eq!(at(Mode::Review, &parts, width), want, "review at {width}");
    }
}

#[test]
fn walkthrough_and_overview_give_way_in_their_own_order() {
    let parts = walkthrough();
    for (width, want) in [
        (1000.0, "everything"),
        (840.0, "Request:1"),
        (700.0, "Switch:1 Open:1 Request:1"),
        (480.0, "Switch:2 Speak:1 Open:1 Request:1"),
        (352.0, "Switch:2 Steps:1 Arrows:1 Speak:1 Open:1 Request:1"),
        (320.0, "Switch:2 Steps:1 Arrows:1 Speak:1 Open:2 Request:1"),
    ] {
        assert_eq!(at(Mode::Walkthrough, &parts, width), want, "walkthrough at {width}");
    }
    let parts = overview();
    for (width, want) in [(1280.0, "everything"), (840.0, "everything"), (700.0, "Switch:1"), (320.0, "Switch:2")] {
        assert_eq!(at(Mode::Overview, &parts, width), want, "overview at {width}");
    }
}

#[test]
fn a_narrower_bar_never_draws_more_than_a_wider_one_and_never_draws_what_does_not_fit_while_it_can_give_something_up() {
    for (mode, mode_parts) in [(Mode::Review, review()), (Mode::Walkthrough, walkthrough()), (Mode::Overview, overview())] {
        let (parts, kept) = &mode_parts;
        // The switch changes form at its own widths, which moves what is left for the rest: the rest is compared between the same two forms.
        let mut last: Option<(Plan, u8)> = None;
        let mut width = 2000.0;
        while width >= 280.0 {
            let form = switch_form(width);
            let plan = fit(width, fixed(width, *kept), parts, order(mode)).with(Id::Switch, form);
            if let Some((before, last_form)) = last
                && last_form == form
            {
                for p in parts {
                    assert!(plan.level(p.id) >= before.level(p.id), "{mode:?} at {width}: {:?} came back", p.id);
                }
            }
            let need = fixed(width, *kept) + parts.iter().map(|p| p.width(plan.level(p.id))).sum::<f32>();
            let leanest = fit(1.0, fixed(width, *kept), parts, order(mode)).with(Id::Switch, form);
            // Either it fits, or it is the leanest the mode's order goes.
            assert!(need <= width || plan == leanest, "{mode:?} at {width}: needs {need}");
            last = Some((plan, form));
            width -= 8.0;
        }
    }
}

#[test]
fn before_the_card_is_laid_out_everything_is_drawn_and_a_piece_the_bar_lacks_is_never_touched() {
    let (parts, kept) = review();
    assert_eq!(drawn(fit(0.0, fixed(0.0, kept), &parts, order(Mode::Review))), "everything");
    // A Review bar with no viewed toggle (no file under the cursor) and no counts: the steps that name them change nothing.
    let lean: Vec<Part> = parts.into_iter().filter(|p| !matches!(p.id, Id::Viewed | Id::Counts)).collect();
    let plan = fit(352.0, fixed(352.0, kept), &lean, order(Mode::Review));
    assert_eq!(plan.level(Id::Viewed), 0);
    assert_eq!(plan.level(Id::Counts), 0);
}
