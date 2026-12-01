//! Walkthrough mode in the `next` view: which of its screens the view is on. A change that has no walkthrough, one being written, one that could not be made
//! and one that is only a summary are [`super::states`]'; one with steps is Read ([`super::read`]) or Play ([`super::play`]), by the window's setting.

use super::super::generate::Last;
use super::super::ChangeView;
use super::{play, read, states};
use crate::settings::WalkLayout;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use rune::{El, row};

/// What Walkthrough mode shows for the view of `space` when the change is read and its source is the range.
pub fn build(s: &Rundr, v: &ChangeView, p: &'static Pal, space: &str, layer: &mut Vec<El>) -> El {
    let failed = matches!(v.generation.last, Some(Last::Failed(_)) | Some(Last::Checks { .. })) && !v.generation.running();
    match v.walkthrough.as_ref() {
        None if v.generation.running() => row().key("walk").w_full().grow(1.0).min_h(0.0).child(states::phases_column(s, v, p)).child(states::generating(s, v, p)),
        None if failed => states::failed(s, v, p),
        None => states::none(s, v, p, space),
        Some(_) if v.steps().is_empty() && v.generation.running() => row().key("walk").w_full().grow(1.0).min_h(0.0).child(states::phases_column(s, v, p)).child(states::generating(s, v, p)),
        Some(_) if v.steps().is_empty() && failed => states::failed(s, v, p),
        Some(_) if v.steps().is_empty() => states::summary(s, v, p),
        Some(_) if s.walk_is_read() => read::build(s, v, p, space, layer, WalkLayout::Read),
        Some(_) => play::build(s, v, p, space, layer),
    }
}
