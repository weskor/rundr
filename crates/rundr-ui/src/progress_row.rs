//! The one row rundr shows a fraction with, after OpenCode's usage rows (`plugins/usage/view.luau`, the usage dialog `shots/oc/usage-*`): a label in 13/530 at the
//! left, the value at the right in tabular numerals ("2 of 4"), and under them a 4 pt bar, the share that is full in the base ink on a track of `layer3`. A row may
//! also carry a muted line under its label (what the fraction is of) and figures between the label and the value (a kind of file's files and lines). The caller
//! gives it its padding, its press and its fill: the Summary dialog's rows, "By kind" in both Overviews and the closing summary, the walkthrough's steps done.

use opencode_ui::palette::Pal;
use opencode_ui::style::UI_MED;
use crate::tokens::ty;
use rune::{El, col, el, row, text};

/// The bar's height and the row's gap between its head and the bar.
pub const BAR_H: f32 = 4.0;
const GAP: f32 = 8.0;

/// What a row says.
pub struct Progress {
    /// The row's element key.
    pub key: String,
    pub label: String,
    /// A muted line under the label.
    pub detail: Option<String>,
    /// Figures between the label and the value, each at its own width.
    pub extra: Vec<El>,
    /// The value, at the right, and the key of its text (`figure`).
    pub value: String,
    pub value_key: &'static str,
    /// The value's width, where the values of several rows line up under a heading.
    pub value_w: Option<f32>,
    /// How much of the bar is full, 0 to 1.
    pub share: f32,
}

impl Progress {
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl Into<String>, share: f32) -> Self {
        Progress { key: key.into(), label: label.into(), detail: None, extra: Vec::new(), value: value.into(), value_key: "figure", value_w: None, share }
    }

    pub fn detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail;
        self
    }

    pub fn extra(mut self, extra: Vec<El>) -> Self {
        self.extra = extra;
        self
    }

    pub fn value_key(mut self, key: &'static str, width: Option<f32>) -> Self {
        (self.value_key, self.value_w) = (key, width);
        self
    }
}

/// A 4 pt bar: `share` of it full in the base ink on a track of `layer3`.
pub fn bar(p: &Pal, share: f32) -> El {
    row().key("bar").w_full().h(BAR_H).radius(BAR_H / 2.0).fill(p.layer3).clip_rounded(BAR_H / 2.0).child(el().key("bar-fill").h_full().w_frac(share.clamp(0.0, 1.0)).fill(p.text))
}

/// The row: its head (label, figures, value) over its bar.
pub fn build(p: &Pal, r: Progress) -> El {
    let Progress { key, label, detail, extra, value, value_key, value_w, share } = r;
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(label.clone()).font(UI_MED).color(p.text).single_line().key("label"))
        .children(detail.map(|d| text(d).font(ty::BODY).color(p.muted).wrap().key("detail")));
    let figure = text(value.clone()).font(ty::UI_TNUM).color(p.text).single_line();
    // Under a heading the value is a cell of its own width (its text is the cell's child); alone it is the text.
    let figure = match value_w {
        Some(w) => row().key(value_key).w(w).justify_end().child(figure),
        None => figure.key(value_key),
    };
    let head = row().key("progress-head").w_full().gap(12.0).items_start().child(words).children(extra).child(figure);
    col().key(key).w_full().gap(GAP).label(format!("{label}: {value}")).child(head).child(bar(p, share))
}
