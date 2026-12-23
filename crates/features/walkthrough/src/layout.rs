//! The Read page's layout: a pure function of the panel's width, as `rundr_change::bar` is of the bar's. It says how wide the page is, how wide its prose is (a comfortable measure, not the page's
//! width) and whether the page is one narrow column. Nothing here draws; `readview` draws what it says. Table-tested.
//!
//! | Panel (card) | What the page is |
//! |---|---|
//! | under 760 | one column, the steps in the bar's dropdown; prose, code and tables are the column's width; the Map is a folded row until it is opened |
//! | 760 and more | the list beside the page when the card is 900 or more (else the dropdown); the page is the column (at most 1100, centred), the prose at most 720 at its left; the code, the tables and the Map (under the lead and the file chips, 220 high at most, open or folded) the page's width |
//!
//! The Play layout's is [`play`], the same kind of function of the panel's size: how the stage and the code share the room, how wide the pair is at most (centred when the card is wider), the narration's
//! measure, how tall the stage grows before the narration and the transport come up to it, and how large the diagram is drawn at most.
//!
//! | Card | What Play is |
//! |---|---|
//! | under 1000 | stacked: the stage, the narration and the transport above, the code under them (40 % of the height by default, at least 140) |
//! | 1000 up to 1524 | side by side: the code pane 42 % of the card (at least 320, the left pane at least 400), the left pane the rest |
//! | 1524 up to 1760 | the code pane stays 640 and the stage takes what grows |
//! | 1760 and more | the same pair at 1760, centred (the code pane 640, the stage 1120): more room is margin |
//!
//! In either the narration is at most 720 wide, and the transport under it is as wide; the stage is as tall as its diagram needs ([`stage_h`], at most 600), so the narration stands right under the figure, and the stage, the narration and the transport are one group, centred in the left pane's height.

/// Under this card width the page is one column and the Map is folded until it is opened.
pub const NARROW_BELOW: f32 = 760.0;
/// The card width under which the steps' list folds into the bar's dropdown (`read::rail_folded`).
pub const RAIL_FOLDS_BELOW: f32 = 900.0;
/// The page's side padding.
pub const SIDE: f32 = 24.0;
/// The widest the page is, and the widest its prose is.
pub const PAGE_MAX: f32 = 1100.0;
pub const PROSE_MAX: f32 = 720.0;
/// The least a page is, however narrow the panel.
pub const PAGE_MIN: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// One column: the card is under [`NARROW_BELOW`].
    pub narrow: bool,
    /// What the code, the Map and the tables are as wide as.
    pub page: f32,
    /// What the prose is as wide as.
    pub prose: f32,
}

/// The layout for a card `card_w` wide whose main column (the page's room, the list taken out) is `main_w` wide; either is 0 before the first layout.
pub fn plan(card_w: f32, main_w: f32) -> Plan {
    let room = if main_w > 0.0 { main_w } else if card_w > 0.0 { if card_w < RAIL_FOLDS_BELOW { card_w } else { card_w - crate::stepsview::LIST_W } } else { PAGE_MAX };
    let page = (room - 2.0 * SIDE).clamp(PAGE_MIN, PAGE_MAX);
    Plan { narrow: card_w > 0.0 && card_w < NARROW_BELOW, page, prose: page.min(PROSE_MAX) }
}

// ---- Play ---------------------------------------------------------------------------------------------------------------------

/// The card's width under which Play's panes stack.
pub const STACK_BELOW: f32 = 1000.0;
/// The left pane's least width and the code pane's least width, side by side.
pub const LEFT_MIN: f32 = 400.0;
pub const RIGHT_MIN: f32 = 320.0;
/// The code pane's share of the pair until the divider is dragged: side by side, and stacked.
pub const SHARE: f32 = 0.42;
pub const SHARE_STACKED: f32 = 0.40;
/// The widest the pair of panes is (the card's width beyond it is the margin either side), and the widest the code pane is until the divider has been dragged (a line of code
/// of 80 columns and its gutter): what is more goes to the stage, whose diagram needs the width.
pub const PAIR_MAX: f32 = 1760.0;
pub const CODE_MAX: f32 = 640.0;
/// The narration's measure and the transport's width: about what a line of prose reads at.
pub const MEASURE: f32 = 720.0;
/// The tallest the stage grows; what the column has beyond the stage, the narration and the transport is the room above and under the three.
pub const STAGE_MAX_H: f32 = 600.0;
/// How tall the stage grows for a drawing `need` points tall at its own size with its padding (`diagram::Need::full`): as large as it may be drawn, with the margin it keeps in a stage that is not full, and no more.
pub fn stage_h(need: f32) -> f32 {
    let drawing = (need - 2.0 * (crate::diagram::PAD + 1.0)).max(0.0);
    (drawing * PLAY_UPSCALE_MAX / crate::diagram::FILL).max(need).clamp(STAGE_MIN, STAGE_MAX_H)
}

/// What stands under the stage besides the narration's lines: its title and padding, and the transport with its margins.
pub const UNDER_STAGE: f32 = 128.0;

/// What the stage keeps, however much the code takes (stacked).
pub const STAGE_MIN: f32 = 150.0;
/// How many times its size the diagram is drawn at most on Play's stage (the Map of the Read page keeps `diagram::UPSCALE_MAX`): a node's text is 18 / 17 at most, about the step's title.
pub const PLAY_UPSCALE_MAX: f32 = 1.4;
/// The narration's line, the room above and below it, and the transport capsule's height (8 around a 28 pt control).
pub const LINE: f32 = 22.4;
pub const NARRATION_PAD: f32 = 12.0;
pub const CAPSULE_H: f32 = 44.0;
/// The measure of the Read page's prose, OpenCode's readability preset's 560 pt: about 70 characters of the 14 pt prose a line (the preset's own 14.5 pt face is not used: it adds a type style and a weight for a half point).
pub const READ_MEASURE: f32 = 560.0;
/// The least the stacked code pane is, as a share of the card's height, when its excerpts are short; and what an excerpt takes (its header, a line of it).
pub const CODE_MIN_SHARE: f32 = 0.30;
pub const EXCERPT_HEAD: f32 = 48.0;
pub const EXCERPT_ROW: f32 = 24.0;
/// The step's title over the narration (one line of `H1`) and the gap under it.
pub const TITLE_H: f32 = 24.0 + 8.0;

/// What Play's panes come to for a card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    pub stacked: bool,
    /// The width of the pair of panes (the card's, up to [`PAIR_MAX`]; the rest is margin, half either side).
    pub pair: f32,
    /// The code pane's width (side by side) or height (stacked); the left pane has the rest.
    pub code: f32,
    /// The narration's measure.
    pub measure: f32,
    /// How many lines the narration takes at the measure, and how many are shown.
    pub lines: usize,
    pub lines_shown: usize,
}

/// The width of the pair of panes in a card `w` wide.
pub fn pair(stacked: bool, w: f32) -> f32 {
    if stacked { w } else { w.min(PAIR_MAX) }
}

/// The code pane's share of the pair when the divider has not been dragged.
pub fn default_share(stacked: bool, w: f32) -> f32 {
    if stacked { SHARE_STACKED } else { SHARE.min(CODE_MAX / pair(false, w).max(1.0)) }
}

/// Play's panes in a card `w` wide and `h` tall: `share` is the code pane's share of the pair as the divider left it, `lines_of` how many lines the narration takes at a measure.
pub fn play(stacked: bool, w: f32, h: f32, share: Option<f32>, lines_of: impl FnOnce(f32) -> usize) -> Play {
    let pair = pair(stacked, w);
    let share = share.unwrap_or_else(|| default_share(stacked, w));
    // Side by side the left pane is what the code leaves; stacked it is the card's width.
    let side_code = (share * pair).clamp(RIGHT_MIN, (pair - LEFT_MIN).max(RIGHT_MIN));
    let left = if stacked { pair } else { pair - side_code };
    let measure = (left - 2.0 * 24.0).clamp(160.0, MEASURE);
    let lines = lines_of(measure);
    // Stacked, in a short card the narration gives up a line before the stage or the code does.
    let lines_shown = lines.min(if !stacked { 6 } else if h < 640.0 { 2 } else { 3 });
    let code = if stacked {
        // What leaves the stage its least with the narration and the capsule above, and the code at least 140.
        let most = (h - STAGE_MIN - lines_shown as f32 * LINE - TITLE_H - 2.0 * NARRATION_PAD - CAPSULE_H - 24.0).max(140.0);
        (share * h).clamp(140.0_f32.min(most), most)
    } else {
        side_code
    };
    Play { stacked, pair, code, measure, lines, lines_shown }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (card, main) -> (narrow, page, prose): the breakpoints and the limits; the page stays 1100 and its prose 720 however wide the room, and the Map is the page's.
    #[test]
    fn the_layout_for_each_width() {
        let table: [(f32, f32, bool, f32, f32); 9] = [
            (0.0, 0.0, false, 1052.0, 720.0),
            (480.0, 480.0, true, 432.0, 432.0),
            (759.0, 759.0, true, 711.0, 711.0),
            (760.0, 760.0, false, 712.0, 712.0),
            (1210.0, 930.0, false, 882.0, 720.0),
            (1480.0, 1200.0, false, 1100.0, 720.0),
            (1850.0, 1570.0, false, 1100.0, 720.0),
            (3000.0, 2720.0, false, 1100.0, 720.0),
            (200.0, 200.0, true, PAGE_MIN, PAGE_MIN),
        ];
        for (card, main, narrow, page, prose) in table {
            assert_eq!(plan(card, main), Plan { narrow, page, prose }, "card {card}, main {main}");
        }
    }

    /// A row: (card width, card height, stored share, lines) -> (stacked, pair, code, measure, lines shown).
    type Row = (f32, f32, Option<f32>, usize, bool, f32, f32, f32, usize);

    /// (card width, card height, stored share, lines) -> (pair, code, measure, lines shown): the breakpoints, the centred pair's limit and what a dragged divider is allowed.
    #[test]
    fn play_for_each_card() {
        let table: [Row; 13] = [
            // the side panel and 760: stacked, the whole card
            (480.0, 700.0, None, 3, true, 480.0, 700.0 * SHARE_STACKED, 432.0, 3),
            (480.0, 600.0, None, 5, true, 480.0, 240.0, 432.0, 2),
            (480.0, 400.0, None, 2, true, 480.0, 140.0, 432.0, 2),
            (760.0, 700.0, None, 3, true, 760.0, 280.0, 712.0, 3),
            (999.0, 700.0, None, 1, true, 999.0, 280.0, MEASURE, 1),
            // side by side from 1000
            (1000.0, 700.0, None, 3, false, 1000.0, 420.0, 532.0, 3),
            (1280.0, 800.0, None, 6, false, 1280.0, 537.6, 694.4, 6),
            // the pair is capped, and centred in the card: more room is margin, not a wider stage or code pane
            (1524.0, 900.0, None, 2, false, 1524.0, CODE_MAX, MEASURE, 2),
            (1680.0, 900.0, None, 2, false, 1680.0, CODE_MAX, MEASURE, 2),
            (1850.0, 1000.0, None, 2, false, PAIR_MAX, CODE_MAX, MEASURE, 2),
            (3000.0, 1400.0, None, 2, false, PAIR_MAX, CODE_MAX, MEASURE, 2),
            // a dragged divider is the person's: a share of the pair, within the panes' least widths
            (1850.0, 1000.0, Some(0.5), 2, false, PAIR_MAX, 880.0, MEASURE, 2),
            (1000.0, 700.0, Some(0.9), 2, false, 1000.0, 600.0, 352.0, 2),
        ];
        for (w, h, share, lines, stacked, pair, code, measure, shown) in table {
            let got = play(w < STACK_BELOW, w, h, share, |_| lines);
            assert_eq!(got.stacked, stacked, "card {w}x{h}");
            assert!((got.pair - pair).abs() < 0.01 && (got.code - code).abs() < 0.01 && (got.measure - measure).abs() < 0.01 && got.lines_shown == shown, "card {w}x{h}: {got:?}");
        }
    }

    /// The narration's measure follows the left pane, never the 720 it is cut at, and the lines are counted at that measure.
    #[test]
    fn the_lines_are_counted_at_the_measure() {
        let mut seen = 0.0;
        play(false, 1280.0, 800.0, None, |m| {
            seen = m;
            1
        });
        assert_eq!(seen, 1280.0 - 537.6 - 48.0);
    }
}
