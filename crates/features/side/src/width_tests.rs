//! The rules of the split that a wrong answer would break silently: the terminals keep their 80 columns, the panel its 320, and a window that cannot give both maximises the panel.

use super::*;

/// What the Walkthrough's Play wants (`play::STACK_BELOW`).
const WANT_PLAY: f32 = 1000.0;

fn at(window: f32, sidebar: f32) -> Measure {
    Measure { window, sidebar, cell: 8.0, inset: 12.0 }
}

#[test]
fn the_terminals_never_drop_below_80_columns_unless_dragged_and_the_panel_never_below_320() {
    for window in (700..2200).step_by(20) {
        for sidebar in [0.0, 52.0, 240.0] {
            for want in [WANT_UNIFIED, WANT_SPLIT, WANT_PLAY] {
                let m = at(window as f32, sidebar);
                let w = widths(m, None, want);
                if w.fits {
                    assert!(w.terminal >= m.columns(80) - 0.01, "{window} {sidebar} {want}: {w:?}");
                    assert!(w.panel >= PANEL_MIN - 0.01, "{window} {sidebar} {want}: {w:?}");
                    assert!((w.terminal + w.panel - m.row()).abs() < 0.01);
                } else {
                    assert!(m.row() < m.columns(80) + PANEL_MIN);
                }
            }
        }
    }
}

#[test]
fn a_dragged_width_is_held_to_its_limits_at_every_window_size_and_stays_what_it_was_asked_to_be_when_it_fits() {
    let m = at(1440.0, 240.0);
    assert_eq!(widths(m, Some(500.0), WANT_UNIFIED).terminal, 500.0);
    // Below 40 columns, or leaving the panel under 320: held.
    assert_eq!(widths(m, Some(10.0), WANT_UNIFIED).terminal, m.columns(40));
    assert_eq!(widths(m, Some(5000.0), WANT_UNIFIED).panel, PANEL_MIN);
    // A window too narrow for the stored width beside 320 still holds it where it can; one narrower than the 40-column floor and the panel maximises.
    assert!(!widths(at(700.0, 0.0), Some(m.columns(80)), WANT_UNIFIED).fits);
    assert!(widths(at(900.0, 0.0), Some(m.columns(50)), WANT_UNIFIED).fits);
}

#[test]
fn what_the_panel_wants_comes_from_the_preferred_width_and_not_from_the_floor() {
    let m = at(1920.0, 240.0);
    let unified = widths(m, None, WANT_UNIFIED);
    let split = widths(m, None, WANT_SPLIT);
    let play = widths(m, None, WANT_PLAY);
    assert!(unified.panel >= WANT_UNIFIED && split.panel >= WANT_SPLIT);
    assert!(play.terminal >= m.columns(80));
    assert!(play.terminal <= split.terminal && split.terminal <= unified.terminal);
}
