//! Where the detail of the selected task goes: at the right of the list while the window is wide, under it while it is not.

/// The window width from which the detail stands beside the list: the sidebar, a list that holds a row's facts, and a column for the detail.
pub const BESIDE_FROM: f32 = 1100.0;
/// The detail's width beside the list.
pub const DETAIL_W: f32 = 340.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Beside,
    Under,
}

pub fn detail_for(window_width: f32) -> Detail {
    if window_width >= BESIDE_FROM { Detail::Beside } else { Detail::Under }
}
