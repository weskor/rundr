//! What the bar draws at each width, for the three modes: the order in which things give way, as a table of widths. The widths of the pieces are typical ones (what the window
//! measures of the real words); the table pins the order and the rule that nothing is drawn that does not fit, not a pixel.

use super::*;
use crate::Mode;

const MENU: f32 = 36.0; // `⋯` and the gap before it

/// What does not give way: the insets, the menu, and the mode's own (`kept`).
fn fixed(kept: f32) -> f32 {
    2.0 * PAD + MENU + kept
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
    (Vec::new(), 0.0)
}

const ALL: [Id; 16] = [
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
    drawn(fit(width, fixed(*kept), parts, order(mode)))
}

#[test]
fn review_gives_the_info_first_then_the_controls_in_the_stated_order() {
    let parts = review();
    for (width, want) in [
        (1260.0, "everything"),
        (1160.0, "Fold:1"),
        (1060.0, "Fold:1 Layout:1"),
        (940.0, "Fold:1 Layout:1 Viewed:1 Request:1"),
        (860.0, "Counts:1 Fold:1 Layout:1 Viewed:1 Request:1"),
        (660.0, "Counts:1 Index:1 Totals:1 Fold:1 Layout:1 Viewed:1 Request:1"),
        (560.0, "Counts:1 Index:1 Totals:1 Fold:2 Layout:1 Viewed:1 Request:1"),
        (498.0, "Counts:1 Index:1 Totals:1 Fold:2 Layout:2 Viewed:1 Request:1"),
        (384.0, "Counts:1 Index:1 Totals:1 Source:1 Fold:2 Layout:2 Viewed:1 Request:1"),
        (304.0, "Counts:1 Index:1 Totals:1 Source:1 Nav:1 Fold:2 Layout:2 Viewed:2 Request:1"),
        (240.0, "Counts:1 Index:1 Totals:1 Source:1 Nav:1 Fold:2 Layout:2 Viewed:2 Request:1"),
        // The last step: the viewed figure is only its count.
        (224.0, "Counts:1 Index:2 Totals:1 Source:1 Nav:1 Fold:2 Layout:2 Viewed:2 Request:1"),
    ] {
        assert_eq!(at(Mode::Review, &parts, width), want, "review at {width}");
    }
}

#[test]
fn walkthrough_and_overview_give_way_in_their_own_order() {
    let parts = walkthrough();
    for (width, want) in [
        (660.0, "everything"),
        (500.0, "Request:1"),
        (438.0, "Open:1 Request:1"),
        (384.0, "Speak:1 Open:1 Request:1"),
        (256.0, "Steps:1 Arrows:1 Speak:1 Open:1 Request:1"),
        (224.0, "Steps:1 Arrows:1 Speak:1 Open:2 Request:1"),
    ] {
        assert_eq!(at(Mode::Walkthrough, &parts, width), want, "walkthrough at {width}");
    }
    let parts = overview();
    for width in [1280.0, 320.0] {
        assert_eq!(at(Mode::Overview, &parts, width), "everything", "overview at {width}");
    }
}

#[test]
fn a_narrower_bar_never_draws_more_than_a_wider_one_and_never_draws_what_does_not_fit_while_it_can_give_something_up() {
    for (mode, mode_parts) in [(Mode::Review, review()), (Mode::Walkthrough, walkthrough()), (Mode::Overview, overview())] {
        let (parts, kept) = &mode_parts;
        let mut last: Option<Plan> = None;
        let mut width = 2000.0;
        while width >= 280.0 {
            let plan = fit(width, fixed(*kept), parts, order(mode));
            if let Some(before) = last {
                for p in parts {
                    assert!(plan.level(p.id) >= before.level(p.id), "{mode:?} at {width}: {:?} came back", p.id);
                }
            }
            let need = fixed(*kept) + parts.iter().map(|p| p.width(plan.level(p.id))).sum::<f32>();
            let leanest = fit(1.0, fixed(*kept), parts, order(mode));
            // Either it fits, or it is the leanest the mode's order goes.
            assert!(need <= width || plan == leanest, "{mode:?} at {width}: needs {need}");
            last = Some(plan);
            width -= 8.0;
        }
    }
}

#[test]
fn before_the_card_is_laid_out_everything_is_drawn_and_a_piece_the_bar_lacks_is_never_touched() {
    let (parts, kept) = review();
    assert_eq!(drawn(fit(0.0, fixed(kept), &parts, order(Mode::Review))), "everything");
    // A Review bar with no viewed toggle (no file under the cursor) and no counts: the steps that name them change nothing.
    let lean: Vec<Part> = parts.into_iter().filter(|p| !matches!(p.id, Id::Viewed | Id::Counts)).collect();
    let plan = fit(352.0, fixed(kept), &lean, order(Mode::Review));
    assert_eq!(plan.level(Id::Viewed), 0);
    assert_eq!(plan.level(Id::Counts), 0);
}
