//! The notices (see `notices`): one chip each in the sub-bar and never a band under the header, a popover with the sentence and the button, two chips
//! that become one where the sub-bar has no room, and nothing that starts a run or a send by a key.

use super::notices::{self, Action, Kind};
use super::refresh::{Newer, drift::State};
use super::tests::{runtime, scene};
use super::Mode;
use crate::state::Rundr;
use rune::{ElementInfo, Key, KeyEvent, Mods, Runtime};

fn frames(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn keyed<'a>(els: &'a [ElementInfo], key: &str) -> Vec<&'a ElementInfo> {
    els.iter().filter(|e| e.key.as_deref() == Some(key) && !e.exiting).collect()
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    !keyed(&rt.elements(), key).is_empty()
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let els = rt.elements();
    let r = keyed(&els, key)[0].rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

/// The stale walkthrough's scene (Walkthrough mode, the walkthrough written for an earlier range) with newer commits on top: two notices.
fn two(size: (f32, f32)) -> Runtime<Rundr> {
    let mut s = scene("notices-two", "change-stale-walk");
    s.changes.get_mut("sp1").unwrap().range = State::behind(Newer { base: "0".repeat(40), head: "f".repeat(40), commits: 4 });
    let mut rt = runtime(s, size);
    frames(&mut rt);
    rt
}

fn inside_sub_bar(rt: &Runtime<Rundr>, key: &str) -> bool {
    let els = rt.elements();
    let (c, bar) = (keyed(&els, key)[0].rect, keyed(&els, "change-subbar")[0].rect);
    c[0] >= bar[0] && c[0] + c[2] <= bar[0] + bar[2] + 0.5 && c[1] >= bar[1] && c[1] + c[3] <= bar[1] + bar[3] + 0.5
}

#[test]
fn the_notices_of_a_view_are_listed_in_order_each_with_its_own_button_and_the_target_only_says() {
    let mut s = scene("notices-list", "change-stale-walk");
    s.changes.get_mut("sp1").unwrap().range = State::behind(Newer { base: "0".repeat(40), head: "f".repeat(40), commits: 1 });
    let v = &s.changes["sp1"];
    let list = notices::list(&s, v, "sp1");
    assert_eq!(list.iter().map(|n| n.kind).collect::<Vec<_>>(), [Kind::Newer, Kind::Walkthrough]);
    assert_eq!(list.iter().map(|n| n.action).collect::<Vec<_>>(), [Some(Action::Refresh), Some(Action::Regenerate)]);
    assert!(list.iter().all(|n| n.caveat), "newer commits and an old walkthrough are the warnings");
    assert!(list[0].detail[0].starts_with("The branch has 1 commit now"), "{:?}", list[0].detail);
    assert_eq!(list[1].chip, "Walkthrough out of date");
    // The request's other target branch is said, in the neutral style, in Review only, with no button.
    let mut s = scene("notices-target", "change-request");
    let list = notices::list(&s, &s.changes["sp1"], "sp1");
    assert_eq!(list.iter().map(|n| (n.kind, n.action, n.caveat)).collect::<Vec<_>>(), [(Kind::Target, None, false)]);
    assert_eq!(list[0].chip, "merges into develop");
    s.changes.get_mut("sp1").unwrap().mode = Mode::Walkthrough;
    assert!(notices::list(&s, &s.changes["sp1"], "sp1").is_empty(), "Walkthrough does not say what Review compares with");
}

#[test]
fn each_notice_is_one_chip_of_the_sub_bar_and_no_band_stands_under_the_header() {
    let rt = two((1280.0, 800.0));
    for key in ["change-newer", "change-stale"] {
        assert!(has(&rt, key) && inside_sub_bar(&rt, key), "{key}: a chip in the sub-bar");
    }
    assert!(!has(&rt, notices::COLLAPSED), "two chips fit at 1280");
    for strip in ["change-newer-strip", "change-stale-strip", "change-newer-rule", "change-stale-rule"] {
        assert!(!has(&rt, strip), "{strip} is gone");
    }
    // The rule under the sub-bar is directly over the body: nothing of 32 pt is between them.
    let els = rt.elements();
    let rule = keyed(&els, "change-rule")[0].rect;
    let body = keyed(&els, "walk-main").iter().chain(keyed(&els, "read-page").iter()).map(|e| e.rect[1]).fold(f32::MAX, f32::min);
    assert!(body <= rule[1] + rule[3] + 14.0, "the walkthrough starts under the rule: {body} {rule:?}");
    // The chips are neutral to the keyboard: a press on them takes none.
    assert!(keyed(&els, "change-newer").iter().all(|e| !e.focusable));
}

#[test]
fn two_chips_become_one_notices_chip_where_the_sub_bar_has_no_room_and_a_single_notice_never_does() {
    let wide = two((1280.0, 800.0));
    assert!(has(&wide, "change-newer") && has(&wide, "change-stale"));
    let narrow = two((820.0, 700.0));
    assert!(has(&narrow, notices::COLLAPSED) && !has(&narrow, "change-newer") && !has(&narrow, "change-stale"), "one chip at 820 pt");
    assert_eq!(keyed(&narrow.elements(), "change-notices-chip-text")[0].text.as_deref(), Some("2 notices"));
    assert!(inside_sub_bar(&narrow, notices::COLLAPSED));
    // The one chip's popover lists both with their buttons.
    let mut narrow = narrow;
    tap(&mut narrow, notices::COLLAPSED);
    assert!(narrow.state.change_notices.is_open());
    assert!(has(&narrow, "notice-change-newer") && has(&narrow, "notice-change-stale") && has(&narrow, "change-refresh") && has(&narrow, "change-rewrite"));
    // One notice at the same width stays what it is.
    let mut s = scene("notices-one", "change-stale-walk");
    s.changes.get_mut("sp1").unwrap().tree.card_w = 524.0;
    let mut one = runtime(s, (820.0, 700.0));
    frames(&mut one);
    assert!(has(&one, "change-stale") && !has(&one, notices::COLLAPSED));
    let kit = rune_theme_opencode::kit(true);
    let one_notice = notices::list(&one.state, &one.state.changes["sp1"], "sp1");
    assert!(notices::separate(kit, &one_notice, 0.0), "one notice is never collapsed, whatever the room");
    let none_room = {
        let mut both = one_notice.clone();
        both.push(both[0].clone());
        both
    };
    assert!(!notices::separate(kit, &none_room, 10.0) && notices::separate(kit, &none_room, 10_000.0));
}

#[test]
fn the_budget_for_the_chips_is_what_the_card_leaves_after_the_tools_and_the_figures_least() {
    assert_eq!(notices::room(0.0, 80.0, 12.0, 14.0), f32::INFINITY, "before the first layout there is room as far as anyone knows");
    assert_eq!(notices::room(724.0, 92.0, 12.0, 14.0), 724.0 - 2.0 - 28.0 - 92.0 - 12.0 - notices::FIGURES_LEAST);
    assert_eq!(notices::room(300.0, 92.0, 12.0, 14.0), 0.0);
}

#[test]
fn a_press_on_a_chip_opens_the_popover_with_the_sentence_and_the_button_and_escape_closes_it() {
    let mut rt = two((1280.0, 800.0));
    assert!(!has(&rt, "change-notices-content") && !has(&rt, "change-refresh") && !has(&rt, "change-rewrite"), "the buttons are in the popover, which is closed");
    tap(&mut rt, "change-newer");
    assert!(rt.state.change_notices.is_open() && rt.state.change_notices_showing());
    assert!(has(&rt, "change-notices-content"));
    let els = rt.elements();
    let said = |container: &str, key: &str| els.iter().find(|e| e.key.as_deref() == Some(key) && e.path.contains(&format!("/{container}/"))).and_then(|e| e.text.clone());
    assert_eq!(said("notice-change-newer", "title").as_deref(), Some("Newer commits available"));
    assert!(said("notice-change-newer", "detail-0").is_some_and(|d| d.starts_with("The branch has 4 commits now")));
    assert!(said("notice-change-stale", "detail-0").is_some_and(|d| d.starts_with("Written for ")));
    let refresh = keyed(&els, "change-refresh")[0];
    assert_eq!(refresh.label.as_deref(), Some("Refresh"));
    assert!(refresh.path.contains("change-notices"), "{}", refresh.path);
    // While it is open the keys are not the view's (the popover is modal), and Escape closes it.
    assert!(!rt.state.change_has_keys() && rt.state.change_floating());
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    frames(&mut rt);
    assert!(!rt.state.change_notices.is_open() && !has(&rt, "change-notices-content"));
    assert!(rt.state.change_has_keys(), "the keys are the view's again");
}

#[test]
fn regenerate_in_the_popover_opens_the_replace_dialog_and_is_out_of_the_keyboard_s_reach_and_space_r_only_opens_the_popover() {
    let mut rt = two((1280.0, 800.0));
    // `space r` (the action behind it): opens the popover and starts nothing.
    rt.state.change_notices_open_act();
    frames(&mut rt);
    assert!(rt.state.change_notices.is_open() && has(&rt, "change-rewrite"));
    assert!(!rt.state.changes["sp1"].generation.running() && rt.state.overlays.is_empty());
    let button = keyed(&rt.elements(), "change-rewrite")[0].focusable;
    assert!(!button, "Regenerate is a press, never a key: it is not a Tab stop");
    // The press is the ordinary Regenerate: a walkthrough is there, so the dialog asks before anything is replaced.
    tap(&mut rt, "change-rewrite");
    assert!(!rt.state.change_notices.is_open(), "the popover goes first");
    assert!(!rt.state.overlays.is_empty(), "the Regenerate walkthrough dialog");
    assert!(!rt.state.changes["sp1"].generation.running(), "nothing runs until its Danger button");
    // Without notices `space r` does nothing.
    let mut s = scene("notices-none", "change-review");
    s.change_notices_open_act();
    assert!(!s.change_notices.is_open());
}

#[test]
fn the_popover_closes_with_the_view_and_a_popover_whose_notices_are_gone_holds_no_keys() {
    // The walkthrough's scene with newer commits only: the one notice goes when the range is refreshed (or the commits are gone).
    let mut rt = runtime(scene("notices-gone", "change-stale"), (1280.0, 800.0));
    frames(&mut rt);
    rt.state.change_notices_open_act();
    assert!(rt.state.change_notices_showing() && !rt.state.change_has_keys(), "a popover that shows holds the keys");
    rt.state.changes.get_mut("sp1").unwrap().range = Default::default();
    assert!(!rt.state.change_notices_showing(), "no notice is left to show");
    assert!(rt.state.change_has_keys(), "so it holds no keys");
    let mut tx = rune::Tx::default();
    rt.state.change_notices = super::notices::popover::State::Open { space: "sp1".to_owned() };
    rt.state.change_mode(Mode::Review, &mut tx);
    assert!(!rt.state.change_notices.is_open(), "a change of mode closes it");
}

#[test]
fn a_popover_whose_notice_went_closes_with_it_and_the_next_notice_does_not_open_it_again() {
    // The flag stayed up with nothing to show: the popover vanished, and came back by itself when a notice did, and `space r` then closed what was not open.
    let mut rt = runtime(scene("notices-return", "change-stale"), (1280.0, 800.0));
    frames(&mut rt);
    rt.state.change_notices_open_act();
    assert!(rt.state.change_notices_showing());
    let newer = std::mem::take(&mut rt.state.changes.get_mut("sp1").unwrap().range);
    rt.state.poll_change_at(1.0, &mut rune::Tx::default());
    assert!(!rt.state.change_notices.is_open(), "the poll saw the notice go and closed the popover");
    rt.state.changes.get_mut("sp1").unwrap().range = newer;
    rt.state.poll_change_at(1.1, &mut rune::Tx::default());
    frames(&mut rt);
    assert!(!rt.state.change_notices_showing() && !has(&rt, "change-notices-content"), "the notice that came back is a chip, not an open popover");
    rt.state.change_notices_open_act();
    assert!(rt.state.change_notices_showing(), "and `space r` opens it, as it does on a popover that was closed");
}
