//! How the Walkthrough player's column is shared out between its five parts, top to bottom: the step strip, the diagram stage, the caption
//! band, the transport bar and the code panel. One pure function, [`sizes`], is the only place those heights are worked out: the player
//! builds its elements from it, the code panel's scroll and the boundary's drag (`playback`) ask it, and the stage's size, which the
//! pan clamp reads (`pan`), is what it gave the stage.
//!
//! Two cases, by whether the person has dragged the boundary (`Ui.walk_code`: a share of the column, or none):
//! - **Auto** (no share): the code panel is the largest part. The strip, the transport bar and the caption band (exactly the lines the
//!   narration takes at the width it has, one to four, whole lines only) are fixed; the stage is only as tall as its drawing needs at
//!   scale 1 (never under [`STAGE_MIN`], never over [`STAGE_SHARE_MAX`] of the column, past which the drawing shrinks to 0.8 and then
//!   scrolls); the code panel has everything that is left. An excerpt shorter than that panel shrinks the panel to its rows and the stage takes the
//!   rest (so the bottom of the player is not an empty code panel and the diagram has the room), up to [`STAGE_SPARE_MAX`] of the column;
//!   what is still left stays under the last row, the panel's own background.
//! - **Manual** (a share): the person's drag always wins. The panel is that share of the column, held between [`CODE_MIN`] and what leaves
//!   one caption line and [`STAGE_MIN`] of stage; the band keeps as many whole lines as then fit (at least one) and the stage takes the
//!   rest, scrolling over a drawing that no longer fits it.

use super::diagram::Need;
use super::view::LINE_H;

/// The strip above the stage (`view::strip`): its row of `view::STRIP_LINE_H` (36, which holds the Read | Play control) and its rule.
pub const STRIP_H: f32 = 37.0;
/// The transport bar: 42, between two rules.
pub const TRANSPORT_H: f32 = 44.0;
/// The code panel's head: the file row (35) and its rule.
pub const HEAD_H: f32 = 36.0;
/// The caption's lines: body copy at 17 on a 26 line, and the padding above and below them inside the band, which has a 1 pt rule on top.
pub const CAPTION_LINE: f32 = 26.0;
pub const CAPTION_PAD: f32 = 12.0;
/// The most lines the band shows; a longer narration scrolls inside it.
pub const CAPTION_MAX_LINES: usize = 4;
/// The stage is never given less than this, whatever the drag.
pub const STAGE_MIN: f32 = 120.0;
/// The most of the column the stage takes of its own accord.
pub const STAGE_SHARE_MAX: f32 = 0.4;
/// The most of the column the stage takes when the excerpt is short and the code panel has rows to spare.
pub const STAGE_SPARE_MAX: f32 = 0.55;
/// The code panel is never shorter than this: its head and two rows, a little more.
pub const CODE_MIN: f32 = 96.0;
/// What `=` and `-` change the code panel by: three rows.
pub const KEY_ROWS: f32 = 3.0;
/// What the old versions saved for a person who never dragged: their default share, which means "auto" now.
pub const OLD_DEFAULT_SHARE: f32 = 0.35;

/// What the layout is asked.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    /// The height of the player's column (everything but the footer).
    pub column: f32,
    /// How many lines the narration takes at the width the band has, however many (at least one).
    pub caption_lines: usize,
    /// How tall the stage has to be for the drawing at 0.8 and 1 times its size.
    pub need: Need,
    /// How many rows the step's excerpt has.
    pub rows: usize,
    /// The share of the column the person gave the code panel, if they did.
    pub share: Option<f32>,
}

/// Where the column's parts are, in whole points where the column is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub column: f32,
    pub stage: f32,
    /// The caption band, and how many whole lines of text it shows.
    pub band: f32,
    pub band_lines: usize,
    /// The code panel, with its head, and the least and most it can be.
    pub code: f32,
    pub code_min: f32,
    pub code_max: f32,
    /// Whether the person's share decided the panel.
    pub manual: bool,
}

/// The band for `lines` whole lines: a rule, the padding, the lines.
pub fn band_of(lines: usize) -> f32 {
    lines as f32 * CAPTION_LINE + 2.0 * CAPTION_PAD + 1.0
}

impl Sizes {
    /// The code panel's viewport (its rows' room under the head).
    pub fn code_view(&self) -> f32 {
        (self.code - HEAD_H).max(0.0)
    }

    /// The share of the column that gives the panel `code` points.
    pub fn share_of(&self, code: f32) -> f32 {
        code.clamp(self.code_min, self.code_max) / self.column.max(1.0)
    }

    /// The share `=` (`rows` more) and `-` (fewer) give: from what the panel is now, whether that came from a share or not.
    pub fn nudged(&self, rows: f32) -> f32 {
        self.share_of(self.code + rows * LINE_H)
    }

    /// The share a drag gives the panel when the pointer is `dy` points down from where it was pressed with the panel `from` tall: the
    /// pointer past the limits stores the limit, and coming back is measured from the press, so it is on the boundary again at once.
    pub fn dragged(&self, from: f32, dy: f32) -> f32 {
        self.share_of(from - dy)
    }
}

/// How many whole caption lines fit in `room` points of band (rule and padding included), at least one and at most `wanted`.
fn lines_in(room: f32, wanted: usize) -> usize {
    let fit = ((room - 2.0 * CAPTION_PAD - 1.0) / CAPTION_LINE).floor();
    (fit.max(1.0) as usize).min(wanted.max(1))
}

/// The first caption line the band shows when the word being spoken is on `line` (from 0) of `total`, `visible` lines at a time: the text
/// scrolls by whole lines, keeps one line before the word in view where the band has room for two, and stops at the last line.
pub fn top_line(line: usize, total: usize, visible: usize) -> usize {
    let visible = visible.max(1);
    let behind = usize::from(visible > 1);
    line.saturating_sub(behind).min(total.saturating_sub(visible))
}

/// The most of a column of `column` points the stage takes of its own accord: two fifths, and never under its least.
pub fn stage_cap(column: f32) -> f32 {
    (column * STAGE_SHARE_MAX).floor().max(STAGE_MIN)
}

/// Shares the column out. See the module's comment for the rules.
pub fn sizes(ask: Ask) -> Sizes {
    let column = ask.column.max(1.0);
    let fixed = STRIP_H + TRANSPORT_H;
    let wanted = ask.caption_lines.clamp(1, CAPTION_MAX_LINES);
    let code_max = (column - fixed - band_of(1) - STAGE_MIN).max(CODE_MIN).floor();
    let stage_cap = stage_cap(column);
    let finish = |lines: usize, code: f32, manual: bool| {
        let band = band_of(lines);
        let code = code.round();
        Sizes { column, stage: (column - fixed - band - code).max(0.0), band, band_lines: lines, code, code_min: CODE_MIN, code_max, manual }
    };
    if let Some(share) = ask.share.filter(|s| s.is_finite()) {
        let code = (share.clamp(0.0, 1.0) * column).round().clamp(CODE_MIN, code_max);
        let lines = lines_in(column - fixed - STAGE_MIN - code, wanted);
        return finish(lines, code, true);
    }
    // Auto. The band keeps its lines unless the stage's and the code's least would not fit with them.
    let lines = lines_in(column - fixed - STAGE_MIN - CODE_MIN, wanted);
    let avail = column - fixed - band_of(lines);
    let drawn = if ask.need.full > 0.0 { ask.need.full.ceil() } else { STAGE_MIN };
    let stage = drawn.clamp(STAGE_MIN, stage_cap).min((avail - CODE_MIN).max(STAGE_MIN));
    // The excerpt's own height (the panel is never shorter than its least): what the panel has over that goes to the stage, so a two-line excerpt is not
    // a hall of empty code panel under a small diagram. The stage takes it up to [`STAGE_SPARE_MAX`] of the column; the rest stays with the panel.
    let content = (HEAD_H + ask.rows as f32 * LINE_H).max(CODE_MIN);
    let spare = (avail - stage - content).max(0.0);
    let stage = if spare > 0.0 { (stage + spare).min((column * STAGE_SPARE_MAX).floor()).max(stage) } else { stage };
    finish(lines, avail - stage, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawing a stage of `full` points holds at scale 1 (the diagram keeps 50 points of padding).
    fn need(full: f32) -> Need {
        Need { full }
    }

    fn ask(column: f32, caption_lines: usize, need: Need, rows: usize, share: Option<f32>) -> Ask {
        Ask { column, caption_lines, need, rows, share }
    }

    /// Every part adds up to the column, and the least of each is kept.
    fn whole(s: &Sizes) {
        assert_eq!(STRIP_H + s.stage + s.band + TRANSPORT_H + s.code, s.column, "{s:?}");
        assert!(s.stage >= STAGE_MIN && s.code >= CODE_MIN && s.band_lines >= 1, "{s:?}");
        assert_eq!(s.band, band_of(s.band_lines), "a band is whole lines: {s:?}");
    }

    #[test]
    fn auto_with_a_small_diagram_and_a_long_excerpt_gives_the_code_more_than_half_the_column() {
        // A diagram of three boxes needs 110 points of stage at scale 1 (its padding and one row of boxes): the stage's least, 120, is what it gets.
        for column in [676.0, 800.0, 1076.0] {
            let s = sizes(ask(column, 3, need(110.0), 60, None));
            whole(&s);
            assert!(!s.manual);
            assert_eq!(s.stage, 120.0, "only as tall as the drawing needs at scale 1, and not under the least");
            assert!(s.code >= 0.55 * column, "{column}: the code has {} of {}", s.code, column);
            assert_eq!(s.band_lines, 3);
        }
        // One that needs 160 gets 160, and the code still has more than half of a column of 800 or more.
        for column in [800.0, 1076.0] {
            let s = sizes(ask(column, 3, need(160.0), 60, None));
            assert_eq!(s.stage, 160.0);
            assert!(s.code >= 0.55 * column, "{column}: {}", s.code);
        }
    }

    #[test]
    fn auto_with_a_big_diagram_caps_the_stage_at_two_fifths_of_the_column() {
        let s = sizes(ask(676.0, 3, need(500.0), 60, None));
        whole(&s);
        assert_eq!(s.stage, (676.0f32 * 0.4).floor());
        let (small, big) = (sizes(ask(1076.0, 3, need(900.0), 60, None)), sizes(ask(480.0, 3, need(900.0), 60, None)));
        assert_eq!((small.stage, big.stage), (430.0, 192.0));
        // A diagram that needs nothing (none drawn) still has its least.
        assert_eq!(sizes(ask(676.0, 3, Need::default(), 60, None)).stage, STAGE_MIN);
        // The least stage wins over a short drawing: 120 even for a need of 60.
        assert_eq!(sizes(ask(676.0, 3, need(60.0), 60, None)).stage, STAGE_MIN);
    }

    #[test]
    fn auto_with_a_short_excerpt_shrinks_the_panel_to_its_rows_and_the_stage_takes_the_rest_up_to_over_half_the_column() {
        let n = need(200.0);
        let long = sizes(ask(676.0, 3, n, 60, None));
        let short = sizes(ask(676.0, 3, n, 2, None));
        whole(&short);
        assert_eq!(long.stage, 200.0);
        let most = (676.0f32 * STAGE_SPARE_MAX).floor();
        assert_eq!(short.stage, most, "the stage grew with the spare, to over half the column and no further");
        assert!(short.code >= HEAD_H + 2.0 * LINE_H, "the excerpt is whole");
        assert_eq!(short.code, long.code + long.stage - most, "the panel is what the stage left: {}", short.code);
        assert!(short.code < long.code - 100.0, "and no hall of empty code panel: {} against {}", short.code, long.code);
        // Where the excerpt is not short, nothing is given back.
        let some = sizes(ask(676.0, 3, n, 25, None));
        assert_eq!(some.stage, 200.0);
        // A drawing that needs more than 40 % is held there until the excerpt is short, and then the stage takes the spare as well.
        let big = sizes(ask(676.0, 3, need(500.0), 60, None));
        assert_eq!(big.stage, 270.0);
        assert_eq!(sizes(ask(676.0, 3, need(500.0), 2, None)).stage, most);
        // The excerpt that exactly fills the panel gives nothing back; one row more or less gives the difference.
        let fill = ((long.code - HEAD_H) / LINE_H).floor();
        // (The code is 292 tall now that the strip is 36 and its rule: twelve rows and 16 points over.)
        assert_eq!(fill, 12.0, "{}", long.code);
        let spare = long.code - HEAD_H - fill * LINE_H;
        assert_eq!(sizes(ask(676.0, 3, n, 13, None)).stage, 200.0, "one row more than the panel holds gives nothing back");
        assert_eq!(sizes(ask(676.0, 3, n, 12, None)).stage, 200.0 + spare, "the points under the last row of 12 go to the stage");
        assert_eq!(sizes(ask(676.0, 3, n, 11, None)).stage, 200.0 + spare + LINE_H, "and a row less gives twenty more");
    }

    #[test]
    fn the_caption_band_is_whole_lines_one_to_four_and_a_longer_narration_scrolls_in_four() {
        for (wanted, shown) in [(1, 1), (2, 2), (3, 3), (4, 4), (7, 4), (0, 1)] {
            let s = sizes(ask(800.0, wanted, need(160.0), 60, None));
            whole(&s);
            assert_eq!(s.band_lines, shown, "{wanted} lines");
            assert_eq!(s.band, shown as f32 * 26.0 + 25.0, "{wanted} lines are {shown} whole lines and the band's rule and padding, no fraction of a line");
        }
        // In a column too short for the lines with the stage's and the code's least, the band gives lines up, never a part of one.
        let tight = sizes(ask(400.0, 4, need(160.0), 60, None));
        whole(&tight);
        assert!(tight.band_lines < 4 && tight.stage >= STAGE_MIN);
    }

    #[test]
    fn a_manual_share_is_the_panel_held_between_its_least_and_what_leaves_the_stage_its_least() {
        let column = 676.0;
        let n = need(300.0);
        // The share's own height.
        let mid = sizes(ask(column, 3, n, 60, Some(0.5)));
        whole(&mid);
        assert!(mid.manual);
        assert_eq!(mid.code, 338.0);
        assert_eq!(mid.stage, column - STRIP_H - TRANSPORT_H - mid.band - mid.code, "the stage takes what is left");
        // Least, and a share below it.
        let (min, below) = (sizes(ask(column, 3, n, 60, Some(96.0 / column))), sizes(ask(column, 3, n, 60, Some(0.0))));
        assert_eq!((min.code, below.code), (96.0, 96.0));
        whole(&min);
        // Most, and a share beyond it: the stage has its 120 and the band one line.
        let most = 676.0 - STRIP_H - 44.0 - band_of(1) - 120.0;
        let (max, beyond) = (sizes(ask(column, 3, n, 60, Some(most / column))), sizes(ask(column, 3, n, 60, Some(5.0))));
        assert_eq!((max.code, beyond.code), (most, most));
        for s in [max, beyond] {
            whole(&s);
            assert_eq!((s.stage, s.band_lines), (120.0, 1), "{s:?}");
        }
        // Between them the band loses lines before the stage loses points: whole lines only, the stage has the rest.
        let squeezed = sizes(ask(column, 4, n, 60, Some((most - 40.0) / column)));
        whole(&squeezed);
        assert!(squeezed.band_lines >= 1 && squeezed.band_lines < 4 && squeezed.stage >= 120.0, "{squeezed:?}");
        // Short excerpts give nothing back to the stage: the drag wins.
        assert_eq!(sizes(ask(column, 3, n, 1, Some(0.5))).code, 338.0);
        // Not a number: no share at all.
        assert!(!sizes(ask(column, 3, n, 60, Some(f32::NAN))).manual);
    }

    #[test]
    fn a_share_an_old_version_saved_still_works_as_one() {
        let s = sizes(ask(800.0, 3, need(200.0), 60, Some(OLD_DEFAULT_SHARE)));
        whole(&s);
        assert!(s.manual);
        assert_eq!(s.code, 280.0, "35 % of 800");
        let long = sizes(ask(800.0, 3, need(200.0), 60, None));
        assert!(long.code > s.code, "auto gives the code more than that old default");
    }

    #[test]
    fn every_column_height_is_whole_and_keeps_the_least_of_each_part() {
        for column in [400.0, 480.0, 560.0, 676.0, 800.0, 1076.0, 1500.0] {
            for share in [None, Some(0.1), Some(0.35), Some(0.6), Some(0.95)] {
                for lines in [1, 3, 7] {
                    for rows in [1, 10, 200] {
                        let s = sizes(ask(column, lines, need(240.0), rows, share));
                        whole(&s);
                        assert!(s.code <= s.code_max && s.code >= s.code_min, "{s:?}");
                    }
                }
            }
        }
        // 600, 800 and 1200 point windows have columns of about 480, 676 and 1076: with a small diagram the code is the largest part of each
        // in auto, and with one that wants 200 it is where the stage cap (two fifths) and the caption leave it, never under its least.
        for column in [480.0, 676.0, 1076.0] {
            let small = sizes(ask(column, 3, need(110.0), 80, None));
            assert!(small.code > small.stage && small.code > small.band, "{column}: {small:?}");
            let wide = sizes(ask(column, 3, need(200.0), 80, None));
            assert_eq!(wide.stage, 200.0f32.min((column * 0.4).floor()), "{column}: {wide:?}");
            assert!(wide.code >= wide.code_min && (column < 500.0 || wide.code > wide.stage), "{column}: {wide:?}");
        }
    }

    #[test]
    fn a_drag_is_measured_from_the_press_so_the_limits_hold_and_coming_back_is_at_once() {
        let s = sizes(ask(676.0, 3, need(200.0), 60, None));
        let from = s.code;
        // The pointer up 200 gives 200 more.
        let up = sizes(ask(676.0, 3, need(200.0), 60, Some(s.dragged(from, -200.0))));
        assert_eq!(up.code, (from + 200.0).min(s.code_max));
        // Far past either limit stores the limit, and the way back is exact: the same pointer, the same panel.
        let far_up = s.dragged(from, -9000.0);
        let far_down = s.dragged(from, 9000.0);
        assert_eq!((far_up * 676.0).round(), s.code_max);
        assert_eq!((far_down * 676.0).round(), CODE_MIN);
        assert_eq!(((s.dragged(from, -20.0)) * 676.0).round(), from + 20.0, "20 points up from the press, whatever happened in between");
        // `=` and `-` are three rows of 20.
        assert_eq!((s.nudged(KEY_ROWS) * 676.0).round(), from + 60.0);
        assert_eq!((s.nudged(-KEY_ROWS) * 676.0).round(), from - 60.0);
    }

    #[test]
    fn a_long_caption_scrolls_by_whole_lines_and_keeps_the_word_in_the_band() {
        // Seven lines, four shown: the word on line 0 or 1 leaves the top alone, then the text moves a line at a time to the last page.
        let tops: Vec<usize> = (0..7).map(|line| top_line(line, 7, 4)).collect();
        assert_eq!(tops, [0, 0, 1, 2, 3, 3, 3]);
        for line in 0..7 {
            let top = top_line(line, 7, 4);
            assert!((top..top + 4).contains(&line), "line {line} is in the four from {top}");
        }
        // A band of one line shows the word's own; a text that fits scrolls nowhere.
        assert_eq!((0..7).map(|line| top_line(line, 7, 1)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!((0..3).map(|line| top_line(line, 3, 4)).collect::<Vec<_>>(), [0, 0, 0]);
    }
}
