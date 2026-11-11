//! What the sidebar and the review board (`board.rs`) share about a work item's request: the colours of its
//! state, the words, the facts, the right-click menu. The colours are the kit's state tokens, so both
//! appearances have them.

use crate::state::Rundr;
use rune::{Color, El, PopupItem, PopupMenu, Tx};
use rune_kit::Kit;
use rundr_lead::ReviewState;
use serde_json::json;

/// What colours a state: the ink of its label, the tint behind it, and its mark.
pub struct Tone {
    pub ink: Color,
    pub tint: Color,
    pub mark: Color,
}

/// A state's colours (`None`: not looked at yet).
pub fn tone(k: &Kit, state: Option<ReviewState>) -> Tone {
    let c = &k.c;
    let of = |s: &rune_kit::StateColors| Tone { ink: s.fg, tint: s.bg, mark: s.fg };
    match state {
        Some(ReviewState::Comments) => of(&c.warning),
        Some(ReviewState::ChecksFailing) => of(&c.danger),
        Some(ReviewState::Ready) => of(&c.success),
        Some(ReviewState::InReview) => of(&c.info),
        Some(ReviewState::Merged) => Tone { ink: c.text_accent, tint: c.layer_03, mark: c.text_accent },
        Some(ReviewState::Closed | ReviewState::Draft | ReviewState::NoRequest) | None => Tone { ink: c.text_muted, tint: c.layer_03, mark: c.text_faint },
    }
}

/// WCAG contrast of text colour `a` over background `b` (both linear, as the kit holds them).
pub fn contrast(a: rune::Color, b: rune::Color) -> f32 {
    let (x, y) = (a.luminance() + 0.05, b.luminance() + 0.05);
    x.max(y) / x.min(y)
}

/// A state's word as plain text on the sidebar's background (`bg_deep`): `tone().ink` is made for the chip's own
/// tint, and on the plain background the warning's (comments) is 2.35:1 in the light theme. Each word takes the
/// state's own colour while it reads, else the strongest text colour that keeps the hue's weight (`text_base`).
pub fn word_ink(k: &Kit, state: ReviewState) -> rune::Color {
    ink_on(k, tone(k, Some(state)).ink, k.c.bg_deep)
}

/// `own` as text on `bg` while it reads there (4.5:1), else the strongest text colour: the rule for every word that takes
/// a state's colour, whatever it sits on (the sidebar's background, a chip's tint, the surface's head).
pub fn ink_on(k: &Kit, own: rune::Color, bg: rune::Color) -> rune::Color {
    if contrast(own, bg) >= 4.5 { own } else { k.c.text_base }
}

pub(super) fn state_word(state: Option<ReviewState>) -> &'static str {
    state.map_or("checking", ReviewState::label)
}

/// The facts of a request as last read: the number, what waits on the worker (unresolved threads, then the
/// checks), or that there is no request yet. `looked`: a fetch has answered at least once.
pub fn request_facts(review: Option<&rundr_lead::Review>, looked: bool) -> String {
    let Some(review) = review else { return if looked { "no request yet" } else { "not checked yet" }.to_owned() };
    let Some(number) = review.number else { return "no request yet".to_owned() };
    let mut parts = vec![format!("#{number}")];
    if review.unresolved > 0 {
        parts.push(format!("{} unresolved", review.unresolved));
    }
    if review.state != ReviewState::Merged && review.checks.state != rundr_lead::CheckState::None {
        parts.push(checks_short(&review.checks));
    }
    parts.join(" \u{b7} ")
}

/// What a check summary says when there is room for little: what is wrong or still running first.
fn checks_short(checks: &rundr_lead::Checks) -> String {
    let total = checks.passed + checks.failed + checks.pending;
    match (checks.failed, checks.pending) {
        (0, 0) if total > 0 => format!("{}/{total} passed", checks.passed),
        (0, 0) => checks.summary(),
        (failed, _) if failed > 0 => format!("{failed} failed"),
        (_, pending) => format!("{pending} running"),
    }
}

/// The review row's and card's right-click menu: the actions that fit the request as it is now (merging
/// only when it is ready). Native, like every menu here.
pub(super) fn menu(e: El, id: String) -> El {
    e.on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| {
        let id = id.clone();
        let has_request = s.lead.review(&id).is_some_and(|r| r.number.is_some());
        let mut menu = PopupMenu::new().item(PopupItem::new("review", "Review changes\u{2026}")).item(PopupItem::new("go", "Go to worker")).item(PopupItem::new("open", "Open request in browser").enabled(has_request));
        if s.can_merge(&id) {
            menu = menu.item(PopupItem::new("merge", "Merge\u{2026}"));
        }
        menu = menu.item(PopupItem::new("refresh", "Refresh")).separator().item(PopupItem::new("done", "Mark done\u{2026}"));
        tx.popup_menu(menu, press, move |s: &mut Rundr, picked, tx| {
            let name = match picked {
                Some("go") => "review.go",
                Some("open") => "review.request",
                Some("review") => "review.open",
                Some("merge") => "review.merge",
                Some("refresh") => "review.refresh",
                Some("done") => "review.done",
                _ => return,
            };
            s.run(name, json!({ "id": id }), tx);
        });
    })
}

/// The mark a project header carries while its lead may merge a ready request on its own: the permission is never silent.
pub fn may_merge(k: &Kit, key: String) -> El {
    let c = &k.c;
    super::tip(rune::row().key(key).px(5.0).h(16.0).radius(4.0).center_y().border(1.0, c.border_strong).child(rune::text("may merge").font(k.ty.caption()).color(c.text_base)), "This project's lead may merge a ready request on its own (Project settings)")
}

pub(super) fn go(id: String) -> impl Fn(&mut Rundr, &mut Tx) {
    move |s: &mut Rundr, tx: &mut Tx| s.run("review.go", json!({ "id": id }), tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_lead::{Approval, Checks, Mergeable, Review};

    const STATES: [ReviewState; 8] = [ReviewState::Comments, ReviewState::ChecksFailing, ReviewState::Ready, ReviewState::InReview, ReviewState::Merged, ReviewState::Closed, ReviewState::Draft, ReviewState::NoRequest];

    #[test]
    fn every_review_word_reads_on_the_sidebar_in_both_themes() {
        for dark in [true, false] {
            let k = &rune_theme_opencode::kit(dark);
            for state in STATES {
                let (own, ink) = (contrast(tone(k, Some(state)).ink, k.c.bg_deep), contrast(word_ink(k, state), k.c.bg_deep));
                eprintln!("{} {:<10} tone.ink {own:5.2}  word_ink {ink:5.2}", if dark { "dark " } else { "light" }, state.label());
                assert!(ink >= 4.5, "{} in {}: {ink:.2}", state.label(), if dark { "dark" } else { "light" });
            }
        }
    }

    /// The review's P3-2: the state chip and the thread count took the state's own colour on their own backgrounds, 2.35:1 and
    /// 2.31:1 in the light theme. Every state-coloured word of the review surface reads at 4.5:1 on what it sits on, both themes.
    #[test]
    fn every_state_coloured_word_of_the_review_surface_reads_on_its_own_background() {
        for dark in [true, false] {
            let k = &rune_theme_opencode::kit(dark);
            let c = &k.c;
            let theme = if dark { "dark " } else { "light" };
            let mut pairs: Vec<(String, rune::Color, rune::Color)> = STATES.iter().map(|s| (format!("chip {}", s.label()), tone(k, Some(*s)).ink, tone(k, Some(*s)).tint)).collect();
            pairs.extend([
                ("threads count (warning on head)".to_owned(), c.warning.fg, c.surface_base),
                ("fetch error (danger on head)".to_owned(), c.danger.fg, c.surface_base),
                ("left out of the diff (warning on head)".to_owned(), c.warning.fg, c.surface_base),
                ("Sent to the worker (success on toolbar)".to_owned(), c.success.fg, c.surface_base),
                ("agent not running (warning on composer)".to_owned(), c.warning.fg, c.surface_base),
                ("note error (danger on composer)".to_owned(), c.danger.fg, c.surface_base),
                ("thread label (warning on card)".to_owned(), c.warning.fg, c.layer_01),
                ("memory notice (warning on card)".to_owned(), c.warning.fg, c.layer_01),
            ]);
            for (what, own, bg) in pairs {
                let (before, after) = (contrast(own, bg), contrast(ink_on(k, own, bg), bg));
                eprintln!("{theme} {what:<42} own {before:5.2}:1  drawn {after:5.2}:1");
                assert!(after >= 4.5, "{theme} {what}: {after:.2}");
            }
        }
    }

    fn review() -> Review {
        Review {
            state: ReviewState::Comments,
            number: Some(12),
            title: "Fix".into(),
            url: "https://x/12".into(),
            draft: false,
            unresolved: 3,
            checks: Checks::from_counts(24, 1, 0),
            approval: Approval::Needed,
            approved_by: vec![],
            mergeable: Mergeable::No,
            target: "main".into(),
            head: String::new(),
        }
    }

    #[test]
    fn a_tooltip_says_what_the_request_says() {
        assert_eq!(request_facts(Some(&review()), true), "#12 \u{b7} 3 unresolved \u{b7} 1 failed");
        assert_eq!(request_facts(None, false), "not checked yet");
        assert_eq!(request_facts(None, true), "no request yet");
        assert_eq!(request_facts(Some(&Review::none()), true), "no request yet");
    }
}
