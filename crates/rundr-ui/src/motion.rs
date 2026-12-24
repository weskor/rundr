//! The window's motion policy: **instant unless it is listed here** (OpenCode's: "Switching tabs is always instant", "Lists swap at once", "Results land at once").
//!
//! How it is arranged:
//!
//! - The window's content (the sidebar, the titlebar, the panes, the pages and the side panel) is one element, [`instant`]: everything inside it that appears, goes, moves or changes size does so
//!   at once, in every commit, whatever caused it (a key, a press, a poll, a result from another thread). rune's `El::instant_changes`.
//! - A change that animates is a named place and a named reason ([`Reason`]): the element is wrapped in [`animated`] (rune's `El::animated_changes`, which stops the window's rule at it) and the
//!   commit that means the motion calls [`animate`] (rune's `Tx::animated`). Nothing else in the window calls either; the `motion` guardrail counts them and lists each.
//! - A key and a command are not requests for motion: [`at_once`] makes the commit of a key press and of every command (`Rundr::run_as`: a key, a button, the palette, a menu) instant before
//!   anything else, so a pane that arrives with its tab is there at once and a selection lands where it was made. What a command opens and wants to
//!   animate (the side panel, a menu, the wash under the row that was pressed) says so afterwards, and the last word wins.
//! - Reduce motion is resolved in one place, [`set_reduced`], from the setting and the system's own preference (`rundr_settings::ReduceMotion::resolve`); rune lands every animation at once with it
//!   (`Cx::reduced_motion`) and what runs by hand (the walkthrough's player) asks [`reduced`].
//!
//! The curves and times are the tokens of [`crate::tokens::motion`]; no call site writes a duration or a spring.

use rune::{Anim, El, Spring, Transition, Tx};
use std::sync::atomic::{AtomicBool, Ordering};

/// Why something in the window moves instead of landing at once. Each is a line of the list in `docs/design-system.md`, "Motion".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The side panel opening, closing, maximising or restoring (`PANEL`).
    SidePanel,
    /// The narrow window's sidebar drawer and its scrim (`OVERLAY`).
    Drawer,
    /// A tab, a pane or a row being dragged: what it passes steps aside, and where it would land is shown (`CONTROL`); the dragged thing follows the pointer exactly.
    Drag,
    /// A terminal's pane splitting, closing, moving, zooming or flying to the peek from a press: the card flies where it lands (`DISCLOSURE`).
    Flight,
    /// A menu or popover opening from its trigger (OpenCode's popover: it grows in 0.12 s and is gone in the frame it closes; `POPOVER`).
    Popover,
    /// A toast taking its place, fading, pulsing and leaving when its time is up: OpenCode's `toast` (a tween of 0.28 s to move over, 0.16 s to fade, a pulse of 0.16 s, the exit down on a zero-bounce spring of 0.25); a key or a press that closes it is at once.
    Toast,
    /// The walkthrough player's own choreography: the figure's nodes, its framing, the pan (content, not chrome).
    Player,
    /// An agent's state changing by itself: its row slides to its new place in the Agents list and its mark fades from the one state into the other (`CONTROL`), so the person sees which agent it was.
    Status,
    /// What hangs under a row of the sidebar opening and closing: a folder's spaces, a checkout's worktrees, a machine's spaces, an agent's activity (`DISCLOSURE`).
    Fold,
    /// The share of the files viewed growing when one is marked (`DISCLOSURE`).
    Progress,
}

impl Reason {
    /// Every reason, in the order of the list.
    pub const ALL: [Reason; 10] = [Reason::SidePanel, Reason::Drawer, Reason::Drag, Reason::Flight, Reason::Popover, Reason::Toast, Reason::Player, Reason::Status, Reason::Fold, Reason::Progress];

    /// What the frame-time overlay calls it.
    pub fn name(self) -> &'static str {
        match self {
            Reason::SidePanel => "side panel",
            Reason::Drawer => "drawer",
            Reason::Drag => "drag",
            Reason::Flight => "flight",
            Reason::Popover => "popover",
            Reason::Toast => "toast",
            Reason::Player => "player",
            Reason::Status => "status",
            Reason::Fold => "fold",
            Reason::Progress => "progress",
        }
    }
}

thread_local! {
    /// How many commits each reason has made since the window started (what the frame-time overlay lists as what animated).
    static PLAYED: std::cell::RefCell<[u32; 10]> = const { std::cell::RefCell::new([0; 10]) };
}

/// How many commits `why` has asked a motion of since the window started.
pub fn played(why: Reason) -> u32 {
    PLAYED.with_borrow(|p| p[why as usize])
}

/// A commit that means the motion `why` names (`Tx::animated`): the places marked [`animated`] play theirs in it. Under Reduce motion it lands at once: rune keeps a short crossfade for a motion
/// it reduces, and this window says at once.
pub fn animate(tx: &mut Tx, why: Reason) {
    PLAYED.with_borrow_mut(|p| p[why as usize] += 1);
    if reduced() {
        tx.instant();
    } else {
        tx.animated();
    }
}

/// `e` and what it holds move when `why` happens, though the window's content is instant (`El::animated_changes`). Under Reduce motion it is as instant as the rest.
pub fn animated(e: El, _why: Reason) -> El {
    if reduced() { e } else { e.animated_changes() }
}

/// A transition (a fade, a slide, a rise) of an element that plays one: under Reduce motion none.
pub fn transition(t: Transition) -> Transition {
    if reduced() { Transition::none() } else { t }
}

/// A hover curve of what is revealed by the pointer, or any other curve a thing plays on its own: under Reduce motion none.
pub fn curve(a: Anim) -> Anim {
    if reduced() { Anim::INSTANT } else { a }
}

/// An element whose content lands at once unless a place inside is [`animated`]: the window's content, and the content of a place that is animated itself (a side panel's card: it comes and goes
/// on its spring, what it shows does not). Its own entrance and exit are at once too: rune keeps an `instant_changes` element's own transition, so it says none.
pub fn instant(e: El) -> El {
    e.instant_changes().transition(Transition::none())
}

/// The commit of a key or a command lands at once: the first thing either does. Nothing about a key or a command asks for motion; the ones that mean one ask for it afterwards.
pub fn at_once(tx: &mut Tx) {
    tx.instant();
}

/// A change of colour (a selected tab's fill, a ring, a status) lands with the commit as everything else: `Tx::color_motion` with no spring. A commit that runs a command says it first.
pub fn colours_at_once(tx: &mut Tx) {
    tx.color_motion(Spring::NONE);
}

/// The busy arc, turning for as long as it is on screen ([`crate::agent_mark`]); still with Reduce motion.
pub fn turning(e: El) -> El {
    e.looping(crate::tokens::motion::BUSY_TURN)
}

/// What goes on without an agent's mark beside it ([`crate::line_sign`]): fainter and back; still with Reduce motion.
pub fn breathing(e: El) -> El {
    e.looping(crate::tokens::motion::BREATH)
}

/// A loading indicator (a spinner, skeleton rows, a "Reading…" line) that shows only when the work is not done in `LOADING_DELAY`: it is there from the frame it mounts but invisible, then fades
/// in; one that goes before that was never seen. A sequence of rune's own, so it does not depend on what caused the commit and plays under Reduce motion as rune lands every sequence.
pub fn loading(e: El) -> El {
    e.sequence(crate::tokens::motion::loading_in())
}

static REDUCED: AtomicBool = AtomicBool::new(false);

/// What Reduce motion resolved to for the window, from the setting and the system's preference: the view says it once a frame (`rundr_settings::ReduceMotion::resolve`).
pub fn set_reduced(on: bool) {
    REDUCED.store(on, Ordering::Relaxed);
}

/// Whether the window reduces motion: what a thing that runs by hand (a timer-driven step, a pan) asks, as rune's own animations ask `Cx::is_reduced_motion`.
pub fn reduced() -> bool {
    REDUCED.load(Ordering::Relaxed)
}
