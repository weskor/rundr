//! The pieces every row of a settings-like page (Settings, Automations) is made of, in OpenCode's settings pattern (`features/settings` pages: a section title 13/530 over a `layer1`
//! card of rows with hairline dividers, each row the words on the left, a label over a muted description, and its control at the right; no row is under 48).

use rune::{El, col, row, text};
use rune_kit::Kit;

/// The shortest a row is.
pub const ROW_MIN: f32 = 48.0;
/// How wide a field or a chooser at the right of a row is.
pub const CONTROL_W: f32 = 240.0;
/// The side padding of a dropdown that has the card's own fill: its box is not seen at rest, so it hangs this far over the row's edge and its chevron ends where the other controls do.
pub const DROPDOWN_PAD: f32 = 10.0;

/// A section's title over its card: 13/530. The page's column spaces its blocks 24 apart; the title sits 12 above its card, as OpenCode's does.
pub fn heading(k: &Kit, key: impl Into<String>, title: &str) -> El {
    row().key(key.into()).w_full().h(28.0).items_end().pb(6.0).mb(-18.0).child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base))
}

/// A card of rows: `layer_01`, 8 pt corners (an inner card) under a 0.5 pt `border_muted` ring inside, and between one row and the next a 0.5 pt `border` rule, inset as the rows' words are
/// (OpenCode's `settings_card`: `ring_in(border_muted)`, `rule(0.5, border)` between the rows).
pub fn card(k: &Kit, key: impl Into<String>, rows: Vec<El>) -> El {
    let key = key.into();
    let mut card = col().key(key.clone()).w_full().radius(rundr_ui::tokens::radius::CARD_INNER).fill(k.c.layer_01).clip_rounded(rundr_ui::tokens::radius::CARD_INNER).box_shadow(rundr_ui::tokens::elevation::ring_in(k.c.border_muted));
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(col().key(format!("{key}-rule-{i}")).w_full().px(16.0).child(rundr_ui::tokens::border::rule_h(k.c.border_base)));
        }
        card = card.child(r);
    }
    card
}

/// The words of a row: its label over its description.
pub fn words(k: &Kit, key: String, title: &str, detail: &str) -> El {
    let mut words = col().key(key).gap(2.0).min_w(0.0).shrink().child(text(title.to_owned()).font(k.ty.ui).color(k.c.text_base).key("title"));
    if !detail.is_empty() {
        words = words.child(text(detail.to_owned()).font(k.ty.text_xsmall).color(k.c.text_muted).wrap().key("detail"));
    }
    words
}

/// A row: the words at the left (`<key>-words`: they shrink, and wrap, before the control does) and `control` at the right edge.
pub fn line(k: &Kit, key: &'static str, title: &str, detail: &str, control: El) -> El {
    row().key(key).w_full().min_h(ROW_MIN).px(16.0).py(10.0).gap(16.0).center_y().justify_between().child(words(k, format!("{key}-words"), title, detail)).child(control)
}

/// A row whose control is as wide as the card, under the words (a text area).
pub fn stacked(k: &Kit, key: &'static str, title: &str, detail: &str, control: El) -> El {
    col().key(key).w_full().min_h(ROW_MIN).px(16.0).py(12.0).gap(10.0).child(words(k, format!("{key}-words"), title, detail)).child(control)
}

/// A row with only a line of text (a status, an error).
pub fn note(key: &'static str, inner: El) -> El {
    row().key(key).w_full().min_h(ROW_MIN).px(16.0).py(10.0).gap(8.0).center_y().child(inner)
}

/// The kit a segmented control is built with: in light the chosen segment is the `layer_02` pill on the `layer_01` track, as dark's is the deeper `bg_base`, so the choice is found at a glance
/// (the kit's own pill is `bg_base`, white on a near-white track). In dark it is the kit as it is.
pub fn pick_kit(k: &Kit) -> Kit {
    let mut k = k.clone();
    if !k.dark {
        k.c.bg_base = k.c.layer_02;
    }
    k
}
