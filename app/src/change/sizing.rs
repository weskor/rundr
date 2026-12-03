//! How the Walkthrough player's column is shared out between its five parts, top to bottom: the step strip, the diagram stage, the caption
//! band, the transport bar and the code panel. One pure function, [`sizes`], is the only place those heights are worked out: the player
//! builds its elements from it, the code panel's scroll and the boundary's drag (`playback`) ask it, and the stage's size, which the
//! pan clamp reads (`pan`), is what it gave the stage.
//!
//! Two cases, by whether the person has dragged the boundary (`Ui.walk_code`: a share of the column, or none):
//! - **Auto** (no share): the strip, the transport bar and the caption band (exactly the lines the narration takes at the width it has, one to
//!   four, whole lines only) are fixed; the stage is only as tall as its drawing needs at scale 1 (never under [`STAGE_MIN`], never over
//!   [`STAGE_SHARE_MAX`] of the column, past which the drawing shrinks to 0.8 and then scrolls); the code panel has everything that is left.
//!   A drawing in a stage taller than that is scaled up to fill it, to at most [`UPSCALE_MAX`](super::diagram::UPSCALE_MAX) (1.6) times its
//!   size, so its text only ever grows from the type scale and never shrinks below it. An excerpt shorter than that panel makes the panel take only
//!   what the excerpt needs (its head, its rows of [`LINE_H`], and never under [`CODE_MIN`]: no empty code panel under the last row), and
//!   the spare goes, in this order: to the stage, up to [`STAGE_SPARE_MAX`] of the column; to the caption band, up to [`BAND_SPARE_MAX`] more
//!   (the narration is centred in it, its lines still whole); and what is still left is shared equally above the stage and under the panel
//!   ([`Sizes::lead`], [`Sizes::trail`]), so the whole of the column's content (stage, band, transport, panel) is centred in the room
//!   under the strip, which stays at the top.
//! - **Manual** (a share): the person's drag always wins. The panel is that share of the column, held between [`CODE_MIN`] and what leaves
//!   one caption line and [`STAGE_MIN`] of stage; the band keeps as many whole lines as then fit (at least one) and the stage takes the
//!   rest, scrolling over a drawing that no longer fits it. Nothing is given back and nothing is centred.

use super::diagram::Need;
use super::layout::{band, row, space, ty};
use super::view::LINE_H;

/// The strip above the stage (`stepstrip::strip`): its row of `stepstrip::STRIP_LINE_H` (36, which holds the Read | Play control) and its rule.
pub const STRIP_H: f32 = band::SECOND_RULE;
/// The transport bar: 42, between two rules.
pub const TRANSPORT_H: f32 = band::TRANSPORT;
/// The code panel's head: the file row (40) and its rule.
pub const HEAD_H: f32 = row::FILE + space::HAIR;
/// The caption's lines: body copy at 17 on a 26 line, and the padding above and below them inside the band, which has a 1 pt rule on top.
pub const CAPTION_LINE: f32 = ty::NARRATION_LINE;
pub const CAPTION_PAD: f32 = space::MD;
/// The most lines the band shows; a longer narration scrolls inside it.
pub const CAPTION_MAX_LINES: usize = 4;
/// The stage is never given less than this, whatever the drag.
pub const STAGE_MIN: f32 = 120.0;
/// The most of the column the stage takes of its own accord.
pub const STAGE_SHARE_MAX: f32 = 0.4;
/// The most of the column the stage takes when the excerpt is short and the code panel has rows to spare.
pub const STAGE_SPARE_MAX: f32 = 0.6;
/// The most the caption band grows by (beyond its whole lines) when the stage is at its cap and the excerpt is still short: two lines' worth.
pub const BAND_SPARE_MAX: f32 = 2.0 * CAPTION_LINE;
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

/// Where the column's parts are, in whole points where the column is. Top to bottom they add up to the column:
/// `STRIP_H + lead + stage + band + TRANSPORT_H + code + trail`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub column: f32,
    /// The room between the strip and the stage, and under the code panel: what is left when the excerpt is short and the stage and band
    /// are at their caps, shared equally (`lead` is the half that rounds down). Both 0 in Manual and wherever the panel is as tall as the
    /// room leaves it.
    pub lead: f32,
    pub trail: f32,
    pub stage: f32,
    /// The caption band, and how many whole lines of text it shows (the band may be taller than those lines by up to [`BAND_SPARE_MAX`]).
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
    lines as f32 * CAPTION_LINE + 2.0 * CAPTION_PAD + space::HAIR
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
    let fit = ((room - 2.0 * CAPTION_PAD - space::HAIR) / CAPTION_LINE).floor();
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
    if let Some(share) = ask.share.filter(|s| s.is_finite()) {
        let code = (share.clamp(0.0, 1.0) * column).round().clamp(CODE_MIN, code_max);
        let lines = lines_in(column - fixed - STAGE_MIN - code, wanted);
        let band = band_of(lines);
        return Sizes { column, lead: 0.0, stage: (column - fixed - band - code).max(0.0), band, band_lines: lines, code, trail: 0.0, code_min: CODE_MIN, code_max, manual: true };
    }
    // Auto. The band keeps its lines unless the stage's and the code's least would not fit with them.
    let lines = lines_in(column - fixed - STAGE_MIN - CODE_MIN, wanted);
    let avail = column - fixed - band_of(lines);
    let drawn = if ask.need.full > 0.0 { ask.need.full.ceil() } else { STAGE_MIN };
    let mut stage = drawn.clamp(STAGE_MIN, stage_cap).min((avail - CODE_MIN).max(STAGE_MIN));
    let mut band = band_of(lines);
    // The excerpt's own height (the panel is never shorter than its least). Where the panel would have more than that, it takes only that; the
    // spare goes to the stage, then to the band, and what is still left is the centring's.
    let content = (HEAD_H + ask.rows as f32 * LINE_H).max(CODE_MIN);
    let spare = (avail - stage - content).floor();
    if spare <= 0.0 {
        // No room over what the excerpt needs: the panel has what the stage left (a drawing that needs more than its cap scrolls).
        let code = (avail - stage).round();
        let stage = (column - fixed - band - code).max(0.0);
        return Sizes { column, lead: 0.0, stage, band, band_lines: lines, code, trail: 0.0, code_min: CODE_MIN, code_max, manual: false };
    }
    let give = ((column * STAGE_SPARE_MAX).floor() - stage).clamp(0.0, spare);
    stage += give;
    let extra = (spare - give).min(BAND_SPARE_MAX);
    band += extra;
    let leftover = spare - give - extra;
    let lead = (leftover / 2.0).floor();
    let trail = column - fixed - lead - stage - band - content;
    Sizes { column, lead, stage, band, band_lines: lines, code: content, trail, code_min: CODE_MIN, code_max, manual: false }
}

#[cfg(test)]
mod tests {
    

}
