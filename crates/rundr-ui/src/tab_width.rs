//! The title bar's tab strip, the parts that need no window. The kit sizes each tab to its title (`TabStrip::intrinsic_widths`), between a least and a most, and when the strip is full shrinks them in proportion down to the least;
//! only at that width does it scroll. The window needs to know the moment it does, for the "All tabs" button, which takes room from the strip and so cannot be asked of the strip.

use rune_kit::Kit;

/// Whether `count` tabs at the least a tab can shrink to (`floor`, the kit's `min_width`: every tab is held to at least it, so the kit's rule is exactly `count * floor` plus the `gap`s between them) do not fit `room`
/// points (the strip's width with no "All tabs" button): the strip then scrolls.
pub fn overflows(count: usize, room: f32, floor: f32, gap: f32) -> bool {
    count > 1 && count as f32 * floor + (count as f32 - 1.0) * gap > room
}

/// The kit the tab strip is built with: `k`, but with what a tab is filled with while it is the selected one (`pressed`, a translucent white over the
/// strip's ground in the kit) as OpenCode's panel tab has it: `layer_02`, opaque (`features/panels/src/view/strip.rs`, the tab at `side-tab-<id>`: h 28, r 6,
/// `layer2` when active and clear otherwise, its close button on hover). The rest of the tab (the 28 pt pill, its 6 pt radius, the avatar and title, the 20 pt
/// close slot that shows on hover, the middle-click close) is the kit's, which draws OpenCode's own title-bar tab; the pill's 6 pt inset and gap are the kit's
/// and cannot be set from outside it.
pub fn tab_kit(k: &Kit) -> Kit {
    let mut tk = k.clone();
    tk.c.pressed = k.c.layer_02;
    tk
}

/// How far the tab strip starts from its left edge to stay clear of the traffic lights: what the sidebar's own
/// width does not already cover. Nothing in the usual cases (the sidebar, even as a rail, is as wide as the lights
/// need); the lights' whole width when the sidebar is not there.
pub fn tabs_room(lights: f32, sidebar_width: f32) -> f32 {
    (lights - sidebar_width).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::overflows;

    /// The button that lists every tab must come exactly when the strip scrolls: a tab that does not fit and has no button is unreachable by mouse, one that fits and has the button is noise.
    #[test]
    fn scrolls_exactly_when_the_tabs_at_their_floor_do_not_fit() {
        assert!(!overflows(0, 0.0, 120.0, 6.0));
        assert!(!overflows(1, 10.0, 120.0, 6.0), "one tab never scrolls the strip into a menu");
        assert!(!overflows(4, 4.0 * 120.0 + 3.0 * 6.0, 120.0, 6.0), "four tabs at the floor and their gaps fill the room exactly");
        assert!(overflows(4, 4.0 * 120.0 + 3.0 * 6.0 - 0.5, 120.0, 6.0));
    }
}
