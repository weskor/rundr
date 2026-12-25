//! Motion: the curves and times of the window, by what moves (`SPEC.md` 1.6; OpenCode's `style.rs`, `popover/motion.rs`, `sheet.rs`, `toast`, `features/panels`). A hover fill on a
//! row, tab or button is [`INSTANT`], both ways; what *appears* on hover fades on [`HOVER_FADE`]; a thing that opens or moves is a spring or a tween named here. Every motion settles:
//! none keeps the window drawing once it has landed (`app/tests/motion.rs`).
//!
//! | Token | Curve | For |
//! |---|---|---|
//! | `INSTANT` | none | row, tab and button hover fills |
//! | `HOVER_FADE` | tween 0.15 ease | controls revealed on hover |
//! | `CONTROL`, `OVERLAY`, `DISCLOSURE` | spring 0.2, 0.24, 0.3 | a state change, an open or close, layout that moves (the kit's `k.motion.*`) |
//! | `POPOVER`, `POPOVER_CLOSE` | spring 0.12, 0.096 | a popover or menu opening, closing |
//! | `PANEL` | spring 0.3 | a side panel or the sidebar opening, closing |
//! | `SHEET_IN`, `SHEET_OUT` | 0.24 s, 0.2 s on `(0.2,0.8,0.2,1)` | a sheet sliding up, down |
//! | `CHEVRON` | tween 0.15 `(0.4,0,0.2,1)` | a disclosure chevron turning |
//! | `PEEK_DELAY`, `PEEK_IN`, `PEEK_OUT` | 0.08 s, 0.18, 0.13 | the sidebar peeking from a collapsed rail |
//! | `TAB_PULSE` | tween 0.18 ease-out | a busy tab |
//! | `BUSY_TURN` | a turn in 0.9 s, linear | the arc of the busy ring |
//! | `BREATH` | 2.4 s, opacity 1 to 0.4 and back, 30 fps | the sign of a row's second line while checks run or an automation's agent works, where nothing else in the row moves |
//! | `LOADING_DELAY`, `LOADING_HOLD` | 0.25 s, then a fade of 0.15 s; once shown it stays 0.3 s | a loading indicator (a spinner, skeleton rows, a "Reading…" line) shows only for work that is not done by then |
//! | `TAB_PREVIEW_DELAY`, `TAB_PREVIEW_SKIP` | 0.75 s, 0.5 s (counts) | a tab's hover card: the rest before it shows, the streak after one closes |

use rune::{Anim, Beat, Curve, Easing, El, Sequence, Spring, SpringPair, Transition};

/// A row, tab or button's hover fill: at once, both ways.
pub const INSTANT: Anim = Anim::INSTANT;

/// Desktop's `transition: opacity 0.15s ease` on a hover-revealed control.
pub const HOVER_FADE: Anim = opencode_ui::style::HOVER_FADE;

/// The kit's springs (`rune_theme_opencode::kit`): a control changing state.
pub const CONTROL: Spring = Spring::new(0.2, 0.0);
/// Something opening and closing: a popover, a menu, a modal.
pub const OVERLAY: Spring = Spring::new(0.24, 0.0);
/// A fold, the sidebar and what it moves, the pane frames.
pub const DISCLOSURE: Spring = Spring::new(0.3, 0.0);

/// A card flying to where it lands (a pane that a drag drops somewhere else): [`DISCLOSURE`] as the curve of a `matched` element.
pub fn flight() -> Anim {
    DISCLOSURE.into()
}

/// A row of a list that comes or goes with a fold, or moves with its state: it fades while the rows under it slide on [`DISCLOSURE`]; one that goes keeps its place in the list while it closes, so nothing is drawn over it.
pub fn row_fold() -> Transition {
    Transition::opacity().springs(SpringPair::new(DISCLOSURE, CONTROL)).hold_layout()
}

/// One state's mark giving way to another's in the same place: a crossfade on [`CONTROL`].
pub fn mark_swap() -> Transition {
    Transition::opacity().springs(SpringPair::new(CONTROL, CONTROL))
}

/// A popover or menu opening (`popover/motion.rs`: 0.12 s, no bounce) and closing (80 % of it).
pub const POPOVER: Spring = Spring::new(0.12, 0.0);
pub const POPOVER_CLOSE: Spring = Spring::new(0.096, 0.0);

/// The side panel and the sidebar (`SIDE_SPRING`, `SIDEBAR_SPRING`).
pub const PANEL: Spring = Spring::new(0.3, 0.0);

/// A sheet sliding up and down, in seconds, on [`SHEET_EASE`] (`sheet.rs`).
pub const SHEET_IN: f32 = opencode_ui::sheet::SLIDE_IN;
pub const SHEET_OUT: f32 = opencode_ui::sheet::SLIDE_OUT;
pub const SHEET_EASE: Easing = Easing::cubic(0.2, 0.8, 0.2, 1.0);

/// A disclosure chevron turning (`pinned_area.rs:301`).
pub const CHEVRON: Anim = Anim::new(Curve::tween(0.15, Easing::cubic(0.4, 0.0, 0.2, 1.0)));

/// The sidebar peeking from a collapsed rail: rest at the edge, then slide in, and out.
pub const PEEK_DELAY: f32 = 0.08;
pub const PEEK_IN: f32 = 0.18;
pub const PEEK_OUT: f32 = 0.13;

/// A tab's preview card: resting on a tab this long (seconds) shows it (`tab_preview.rs` `OPEN_DELAY`); the next tab's shows at once while the pointer hops across tabs
/// within `TAB_PREVIEW_SKIP` of the last one closing (`SKIP_WINDOW`). It comes and goes without animating.
pub const TAB_PREVIEW_DELAY: f64 = 0.75;
pub const TAB_PREVIEW_SKIP: f64 = 0.5;

/// A busy tab's pulse (`rune-kit` `tab.rs`).
pub const TAB_PULSE: Anim = Anim::new(Curve::tween(0.18, Easing::EASE_OUT));

/// The busy arc's turn: the kit's `Loader`'s 0.9 s.
pub const BUSY_TURN: rune::LoopSpec = rune::LoopSpec::rotation(0.9).fps(60.0);
/// A line's sign while its work goes on: slower and quieter than the busy arc, at half its frames. From full strength, which is where Reduce motion holds it.
pub const BREATH: rune::LoopSpec = rune::LoopSpec::opacity(2.4, 0.0, 1.0, 0.4).fps(30.0);

/// A loading indicator waits this long before it shows (OpenCode waits 0.25 s before a placeholder, `session/inbox/branches.rs` `CHECKOUT_PLACEHOLDER_DELAY`: "so fast loads paint the
/// content directly"), then fades in over [`LOADING_FADE`]. Work that is done by then shows nothing at all.
pub const LOADING_DELAY: f64 = 0.25;
pub const LOADING_FADE: f64 = 0.15;
/// Once an indicator has shown, it stays this long (seconds) from the moment it showed, even when the work ends first: content that lands at 0.26 s does not flash a skeleton for one frame.
/// OpenCode has no such hold (its placeholder only waits, `branches.rs:22`); 0.3 s is rundr's own (`loading.rs`).
pub const LOADING_HOLD: f64 = 0.3;
/// What cannot be seen and is still drawn: rune leaves out what is wholly transparent, and does not take it up again for a fade alone (rune 6e57ad774), so an indicator that began at 0 never came.
const UNSEEN: f32 = 0.004;
const LOADING_BEATS: &[Beat] = &[Beat::new(0.0).opacity(UNSEEN), Beat::new(LOADING_FADE).opacity(1.0).easing(Easing::EASE_OUT)];

/// The keyframes of an indicator that shows late: invisible for [`LOADING_DELAY`], then in.
pub fn loading_in() -> Sequence {
    Sequence::new(LOADING_BEATS).delay(LOADING_DELAY)
}

/// `e` is hidden until its nearest hover group is under the pointer or the keyboard (`hover_group`), then fades in on [`HOVER_FADE`], and out the same way: what OpenCode's
/// `hover_reveal` does. The window's root keeps every other hover instant, so this is the one place a hover has a motion.
pub fn reveal(e: El) -> El {
    let fade = crate::motion::curve(HOVER_FADE);
    e.group_opacity(0.0, 1.0).group_motion(fade, fade)
}

/// [`reveal`] for a mark that gives its place to a revealed control: visible at rest, gone while the group is lit.
pub fn conceal(e: El) -> El {
    let fade = crate::motion::curve(HOVER_FADE);
    e.group_opacity(1.0, 0.0).group_motion(fade, fade)
}

/// The fade of a hover group whose revealed members cannot carry their own (an inert one takes no hover track of its own, `group_opacity` alone on it): the group's curves are
/// [`HOVER_FADE`] both ways and every member that is `group_opacity`'d follows them.
pub fn fade_group(group: El) -> El {
    let fade = crate::motion::curve(HOVER_FADE);
    group.hover_group().hover_motion(fade, fade)
}

