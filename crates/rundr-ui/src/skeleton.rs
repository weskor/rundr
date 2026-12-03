//! Skeleton rows: what a list shows while it loads (OpenCode's `HomeSessionSkeleton`, `home.rs`): rows of one bar each, 8 high, `radius::SMALL`, `layer2`, as wide as a share of the row
//! (`WIDTHS`), under a 16 pt lead square when the real rows have a lead. A loading list body is skeletons, never a sentence or a spinner; a header that is busy has the one ring spinner.

use crate::tokens::{radius, space};
use opencode_ui::palette::Pal;
use rune::{El, col, el, row};

/// How wide each bar is, as a share of the row (`home.rs:365`).
pub const WIDTHS: [f32; 6] = [0.56, 0.38, 0.66, 0.46, 0.30, 0.52];
/// A bar's height.
const BAR_H: f32 = 8.0;

/// One skeleton row of `height`, keyed `key`: a bar as wide as `WIDTHS[i % 6]` of the room, after a 16 pt lead square where `lead`; `px` of padding at both ends.
pub fn line(p: &Pal, key: String, i: usize, height: f32, px: f32, lead: bool) -> El {
    let bar = row().key("bar").grow(1.0).shrink().min_w(0.0).child(el().w_frac(WIDTHS[i % WIDTHS.len()]).h(BAR_H).radius(radius::SMALL).fill(p.layer2));
    let lead = lead.then(|| el().size(space::ICON, space::ICON).radius(radius::SMALL).fill(p.layer2));
    row().key(key).w_full().h(height).px(px).gap(space::S4).center_y().a11y_hidden().children(lead).child(bar)
}

/// `n` rows of the list's own `height`, in a column keyed `key`.
pub fn list(p: &Pal, key: &str, n: usize, height: f32, px: f32, lead: bool) -> El {
    (0..n).fold(col().key(key.to_owned()).w_full().a11y_hidden(), |c, i| c.child(line(p, format!("{key}-{i}"), i, height, px, lead)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_are_the_widths_of_opencode_and_cycle() {
        assert_eq!(WIDTHS.map(|w| (w * 100.0).round() as u32), [56, 38, 66, 46, 30, 52]);
        assert!(WIDTHS.iter().all(|w| *w > 0.0 && *w < 1.0));
    }
}
