//! The rules of the split that a wrong answer would break silently: the panel gets what it wants first (480 for a unified diff) before the terminals give up their 80 columns (down to 60, and only for that 480), a window that
//! cannot give both maximises the panel, and what the person dragged is never replaced.

use super::*;

/// What the Walkthrough's Play wants (`layout::STACK_BELOW`).
const WANT_PLAY: f32 = 1000.0;

fn at(window: f32, sidebar: f32) -> Measure {
    Measure { window, sidebar, cell: 8.0, inset: 12.0 }
}

#[test]
fn the_terminals_keep_80_columns_unless_the_panel_needs_the_room_to_reach_480_and_never_drop_below_60() {
    for window in (700..2200).step_by(20) {
        for sidebar in [0.0, 52.0, 240.0] {
            for want in [WANT_UNIFIED, WANT_SPLIT, WANT_PLAY] {
                let m = at(window as f32, sidebar);
                let w = widths(m, None, want);
                if w.fits {
                    assert!(w.terminal >= m.columns(FLOOR_COLUMNS) - 0.01, "{window} {sidebar} {want}: {w:?}");
                    // Below 80 columns only to bring the panel up to 480, and then to exactly 480.
                    assert!(w.terminal >= m.columns(COMFORT_COLUMNS) - 0.01 || (w.panel - WANT_UNIFIED).abs() < 0.01, "{window} {sidebar} {want}: {w:?}");
                    assert!(w.panel >= WANT_UNIFIED - 0.01, "{window} {sidebar} {want}: {w:?}");
                    assert!(w.terminal <= m.columns(PREFERRED_COLUMNS) + 0.01);
                    assert!((w.terminal + w.panel - m.row()).abs() < 0.01);
                    // A larger want takes only what is left after 80 columns (the terminals' share of the row never moved for it), and never less than 480.
                    if w.terminal < m.columns(PREFERRED_COLUMNS) - 0.01 {
                        let owed = want.min(m.row() - m.columns(COMFORT_COLUMNS)).max(WANT_UNIFIED);
                        assert!((w.panel - owed).abs() < 0.01, "{window} {sidebar} {want}: {w:?}");
                    }
                } else {
                    assert!(m.row() < m.columns(FLOOR_COLUMNS) + WANT_UNIFIED, "{window} {sidebar} {want}: {w:?}");
                }
            }
        }
    }
}

#[test]
fn the_panel_gets_480_first_then_a_larger_want_takes_what_is_left_after_80_columns() {
    // (window, sidebar, terminals, panel): a unified diff has 480 until the terminals are 100 columns, then the panel grows.
    for (window, sidebar, terminal, panel) in [(1280.0, 240.0, 536.0, 480.0), (1440.0, 240.0, 696.0, 480.0), (1728.0, 240.0, 824.0, 640.0), (1920.0, 52.0, 824.0, 1020.0)] {
        let w = widths(at(window, sidebar), None, WANT_UNIFIED);
        assert!(w.fits && (w.terminal - terminal).abs() < 0.01 && (w.panel - panel).abs() < 0.01, "{window} {sidebar}: {w:?}");
    }
    // 1280 with the sidebar open: 80 columns would leave the panel 352, so every want gets 480 and the terminals 536 (64 columns).
    for want in [WANT_UNIFIED, WANT_SPLIT, WANT_PLAY] {
        let w = widths(at(1280.0, 240.0), None, want);
        assert!((w.terminal - 536.0).abs() < 0.01 && (w.panel - 480.0).abs() < 0.01, "{want}: {w:?}");
    }
    // Where the panel has 480 with 80 columns to spare, a split diff and Play keep those 80 columns (1512 open: 664 / 584; 1728 open, Play: 664 / 800).
    for (window, want, terminal, panel) in [(1512.0, WANT_SPLIT, 664.0, 584.0), (1512.0, WANT_PLAY, 664.0, 584.0), (1728.0, WANT_PLAY, 664.0, 800.0), (1440.0, WANT_SPLIT, 664.0, 512.0)] {
        let w = widths(at(window, 240.0), None, want);
        assert!((w.terminal - terminal).abs() < 0.01 && (w.panel - panel).abs() < 0.01, "{window} {want}: {w:?}");
    }
}

#[test]
fn a_dragged_width_is_held_to_its_limits_at_every_window_size_and_stays_what_it_was_asked_to_be_when_it_fits() {
    let m = at(1440.0, 240.0);
    assert_eq!(widths(m, Some(500.0), WANT_UNIFIED).terminal, 500.0);
    // Below 40 columns, or leaving the panel under 320: held.
    assert_eq!(widths(m, Some(10.0), WANT_UNIFIED).terminal, m.columns(40));
    assert_eq!(widths(m, Some(5000.0), WANT_UNIFIED).panel, PANEL_MIN);
    // A width the person dragged to is theirs, whatever the default would be: the old default (80 columns) and the 100-column one are kept at 1280 and 1440.
    for window in [1280.0, 1440.0, 1728.0] {
        let m = at(window, 240.0);
        for dragged in [m.columns(80), m.columns(100)] {
            let w = widths(m, Some(dragged), WANT_UNIFIED);
            assert_eq!(w.terminal, dragged.min(m.row() - PANEL_MIN), "{window} {dragged}: {w:?}");
        }
    }
    // A window too narrow for the stored width beside 320 still holds it where it can; one narrower than the 40-column floor and the panel maximises.
    assert!(!widths(at(700.0, 0.0), Some(m.columns(80)), WANT_UNIFIED).fits);
    assert!(widths(at(900.0, 0.0), Some(m.columns(50)), WANT_UNIFIED).fits);
}
