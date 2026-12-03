//! Walkthrough mode in the Changes view: which of its screens the view is on. A change that has no walkthrough, one being written, one that could not be made
//! and one that is only a summary are [`super::states`]'; one with steps is Read ([`super::readview`]) or Play ([`super::play`]), by the window's setting.

use rundr_change::generate::machine::State;
use super::ChangeView;
use super::{play, states};
use rundr_settings::WalkLayout;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use rune::{El, row};

/// What Walkthrough mode shows for the view of `space` when the change is read and its source is the range.
pub fn build(s: &Rundr, v: &ChangeView, p: &'static Pal, space: &str, layer: &mut Vec<El>) -> El {
    let failed = matches!(v.lesson.generation.state, State::Failed(_) | State::Summary { .. } | State::Kept { .. });
    match v.lesson.walkthrough.as_ref() {
        None if v.lesson.generation.running() => row().key("walk").w_full().grow(1.0).min_h(0.0).child(states::phases_column(s, v, p)).child(states::generating(s, v, p)),
        None if failed => states::failed(s, v, p),
        None => states::none(s, v, p, space),
        Some(_) if v.steps().is_empty() && v.lesson.generation.running() => row().key("walk").w_full().grow(1.0).min_h(0.0).child(states::phases_column(s, v, p)).child(states::generating(s, v, p)),
        Some(_) if v.steps().is_empty() && failed => states::failed(s, v, p),
        Some(_) if v.steps().is_empty() => states::summary(s, v, p),
        Some(_) if s.walk_is_read() => super::readview::build(s, v, p, space, layer, WalkLayout::Read),
        Some(_) => play::build(s, v, p, space, layer),
    }
}
