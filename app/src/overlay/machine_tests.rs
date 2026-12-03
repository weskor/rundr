//! The overlay stack's transitions: every state against every event, then what a person sees of them (the keyboard goes back where it was, to the root when that is
//! gone, in order when overlays are nested).

use super::*;
use crate::machine_table::{self, Spec, outcome};

const BTN: &str = "sidebar-new";

fn confirm() -> Overlay {
    Overlay::Confirm { title: "Close space?".into(), detail: String::new(), action: "Close space".into(), command: "space.close".into(), args: serde_json::Value::Null }
}

fn layer(overlay: Overlay, back: Back) -> Layer {
    Layer { overlay, back }
}

fn to(key: &str) -> Back {
    Back::To(key.into())
}

fn left(back: Back, how: How) -> Option<Left> {
    Some(Left { back, how })
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Closed { .. } => "Closed",
        State::Open { .. } => "Open",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Open(_) => "Open",
        Event::Close { .. } => "Close",
        Event::Dismiss => "Dismiss",
        Event::Gone(_) => "Gone",
        Event::From(_) => "From",
        Event::Drawn => "Drawn",
        Event::Turn { .. } => "Turn",
    }
}

fn back_of(b: &Back) -> String {
    match b {
        Back::Unseen => "?".into(),
        Back::Lost => "lost".into(),
        Back::To(key) => key.clone(),
        Back::Nothing => "-".into(),
        Back::Root => "root".into(),
    }
}

/// The state in one line: its layers, oldest first, each with where it gives the keyboard back to, then what is owed.
fn describe(s: &State) -> String {
    let layers: Vec<String> = s.layers().map(|l| format!("{:?}<{}", l.overlay.kind(), back_of(&l.back))).collect();
    let owed = match s {
        State::Closed { left } | State::Open { left, .. } => left.as_ref().map(|l| format!(" owes {}{}", back_of(&l.back), if l.how == How::Done { " (done)" } else { "" })),
    };
    format!("[{}]{}", layers.join(" "), owed.unwrap_or_default())
}

fn run(mut s: State, e: Event) -> String {
    let before = describe(&s);
    let effects = step(&mut s, e);
    outcome(&before, &describe(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn states() -> Vec<(&'static str, State)> {
    vec![
        ("closed", State::Closed { left: None }),
        ("closed, owing", State::Closed { left: left(to(BTN), How::Cancelled) }),
        ("closed, work done", State::Closed { left: left(to(BTN), How::Done) }),
        ("help, opener unseen", State::Open { below: vec![], top: layer(Overlay::Help, Back::Unseen), left: None }),
        ("help, opener lost", State::Open { below: vec![], top: layer(Overlay::Help, Back::Lost), left: None }),
        ("help", State::Open { below: vec![], top: layer(Overlay::Help, to(BTN)), left: None }),
        ("confirm over help", State::Open { below: vec![layer(Overlay::Help, to(BTN))], top: layer(confirm(), to("help-search")), left: None }),
        ("help, owing", State::Open { below: vec![], top: layer(Overlay::Help, to(BTN)), left: left(to("peek-close"), How::Cancelled) }),
    ]
}

fn events() -> Vec<(&'static str, Event)> {
    vec![
        ("open palette", Event::Open(Overlay::Palette)),
        ("open help", Event::Open(Overlay::Help)),
        ("open confirm", Event::Open(confirm())),
        ("close help", Event::Close { kind: Kind::Help, how: How::Cancelled }),
        ("finish help", Event::Close { kind: Kind::Help, how: How::Done }),
        ("close confirm", Event::Close { kind: Kind::Confirm, how: How::Cancelled }),
        ("dismiss", Event::Dismiss),
        ("gone the button", Event::Gone(BTN.into())),
        ("from the menu", Event::From(Back::Root)),
        ("drawn", Event::Drawn),
        ("turn on a field", Event::Turn { focused: Some("field".into()) }),
        ("turn on nothing", Event::Turn { focused: None }),
        ("turn on the root", Event::Turn { focused: Some(SINK.into()) }),
    ]
}

const EVENTS: [&str; 13] = ["open palette", "open help", "open confirm", "close help", "finish help", "close confirm", "dismiss", "gone the button", "from the menu", "drawn", "turn on a field", "turn on nothing", "turn on the root"];

#[rustfmt::skip]
const ROWS: &[(&str, &[&str])] = &[
    ("closed", &["[Palette<?]", "[Help<?] [ResetHelp]", "[Confirm<?]", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored", "ignored"]),
    ("closed, owing", &[
        "[Palette<sidebar-new]", "[Help<sidebar-new] [ResetHelp]", "[Confirm<sidebar-new]", "ignored", "ignored", "ignored", "ignored",
        "[] owes root", "ignored", "ignored",
        "[] [Return(\"sidebar-new\")]", "[] [Return(\"sidebar-new\")]", "[] [Return(\"sidebar-new\")]"]),
    ("closed, work done", &[
        "[Palette<sidebar-new]", "[Help<sidebar-new] [ResetHelp]", "[Confirm<sidebar-new]", "ignored", "ignored", "ignored", "ignored",
        "[] owes root (done)", "ignored", "ignored",
        "[]", "[]", "[]"]),
    ("help, opener unseen", &[
        "[Help<? Palette<?]", "[Help<?] [ResetHelp]", "[Help<? Confirm<?]", "[] owes ?", "[] owes ? (done)", "ignored", "[] owes ?",
        "ignored", "[Help<root]", "[Help<lost]",
        "[Help<field]", "[Help<-]", "[Help<root]"]),
    ("help, opener lost", &[
        "[Help<lost Palette<?]", "[Help<lost] [ResetHelp]", "[Help<lost Confirm<?]", "[] owes lost", "[] owes lost (done)", "ignored", "[] owes lost",
        "ignored", "ignored", "ignored",
        "ignored", "ignored", "ignored"]),
    ("help", &[
        "[Help<sidebar-new Palette<?]", "[Help<sidebar-new] [ResetHelp]", "[Help<sidebar-new Confirm<?]", "[] owes sidebar-new", "[] owes sidebar-new (done)", "ignored", "[] owes sidebar-new",
        "[Help<root]", "ignored", "ignored",
        "ignored", "ignored", "ignored"]),
    ("confirm over help", &[
        "[Help<sidebar-new Confirm<help-search Palette<?]", "[Confirm<help-search Help<sidebar-new] [ResetHelp]", "[Help<sidebar-new Confirm<help-search Confirm<?]",
        "[Confirm<help-search]", "[Confirm<help-search]", "[Help<sidebar-new] owes help-search", "[Help<sidebar-new] owes help-search",
        "[Help<root Confirm<help-search]", "ignored", "ignored",
        "ignored", "ignored", "ignored"]),
    ("help, owing", &[
        "[Help<sidebar-new Palette<peek-close]", "[Help<sidebar-new] [ResetHelp]", "[Help<sidebar-new Confirm<peek-close]",
        "[] owes sidebar-new", "[] owes sidebar-new (done)", "ignored", "[] owes sidebar-new",
        "[Help<root] owes peek-close", "ignored", "ignored",
        "[Help<sidebar-new] [Return(\"peek-close\")]", "[Help<sidebar-new] [Return(\"peek-close\")]", "[Help<sidebar-new] [Return(\"peek-close\")]"]),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the overlay stack",
        states: states(),
        events: events(),
        state_variant,
        event_variant,
        state_variants: &["Closed", "Open"],
        event_variants: &["Open", "Close", "Dismiss", "Gone", "From", "Drawn", "Turn"],
        run,
        table: &machine_table::matrix(&EVENTS, ROWS),
    });
}

// ---- what a person sees ---------------------------------------------------------------------------------------------------------------------

fn open(s: &mut State, overlay: Overlay, focused: Option<&str>) {
    step(s, Event::Open(overlay));
    assert!(step(s, Event::Turn { focused: focused.map(str::to_owned) }).is_empty(), "an overlay that opens asks for no focus");
}

fn turn(s: &mut State, focused: Option<&str>) -> Vec<Effect> {
    step(s, Event::Turn { focused: focused.map(str::to_owned) })
}

#[test]
fn escape_gives_the_keyboard_back_to_what_held_it_when_the_dialog_opened_and_not_before_the_turn_ends() {
    let mut s = State::default();
    open(&mut s, Overlay::Help, Some(BTN));
    assert!(step(&mut s, Event::Dismiss).is_empty(), "a close hook has no Tx: it asks nothing itself");
    assert!(s.is_empty());
    assert_eq!(turn(&mut s, Some("help-search")), [Effect::Return(BTN.into())], "the keyboard is handed over when the turn ends, to the opener, not to the field it was in");
    assert!(turn(&mut s, Some(BTN)).is_empty(), "and once");
}

#[test]
fn nested_overlays_unwind_in_order_each_to_its_own_opener() {
    let mut s = State::default();
    open(&mut s, Overlay::Help, Some(BTN));
    open(&mut s, confirm(), Some("help-row"));
    step(&mut s, Event::Dismiss);
    assert_eq!(s.last().map(Overlay::kind), Some(Kind::Help), "the confirmation closed, the help is on top");
    assert_eq!(turn(&mut s, None), [Effect::Return("help-row".into())]);
    step(&mut s, Event::Dismiss);
    assert!(s.is_empty());
    assert_eq!(turn(&mut s, None), [Effect::Return(BTN.into())]);
}

#[test]
fn what_a_command_of_a_closing_overlay_opens_goes_back_to_where_the_first_one_did_not_to_its_gone_field() {
    // The palette's "Close space" closes the palette, then asks to confirm: Cancel must land where the palette was opened from.
    let mut s = State::default();
    open(&mut s, Overlay::Palette, Some(BTN));
    step(&mut s, Event::Close { kind: Kind::Palette, how: How::Done });
    step(&mut s, Event::Open(confirm()));
    assert!(turn(&mut s, Some("palette-input")).is_empty(), "the palette's own field is not the opener");
    step(&mut s, Event::Close { kind: Kind::Confirm, how: How::Cancelled });
    assert_eq!(turn(&mut s, None), [Effect::Return(BTN.into())]);
}

#[test]
fn an_overlay_opened_from_a_menu_goes_back_to_the_root_where_the_menu_left_the_keyboard() {
    let mut s = State::default();
    step(&mut s, Event::Open(confirm()));
    step(&mut s, Event::From(Back::Root));
    assert!(turn(&mut s, Some("popup-item-rename")).is_empty(), "the menu's row is not the opener");
    step(&mut s, Event::Dismiss);
    assert_eq!(turn(&mut s, None), [Effect::Root]);
}

#[test]
fn a_close_that_did_the_work_asks_for_no_focus_so_a_pane_the_work_focused_keeps_it() {
    let mut s = State::default();
    open(&mut s, confirm(), Some("term"));
    step(&mut s, Event::Close { kind: Kind::Confirm, how: How::Done });
    assert!(turn(&mut s, Some("confirm-ok")).is_empty());
}

#[test]
fn an_opener_that_has_left_the_window_is_never_asked_for_the_root_is() {
    let mut s = State::default();
    open(&mut s, Overlay::Help, Some("tab-3"));
    step(&mut s, Event::Gone("tab-3".into()));
    step(&mut s, Event::Dismiss);
    assert_eq!(turn(&mut s, None), [Effect::Root]);
    // The same when it goes after the dialog has closed and before the turn ends.
    open(&mut s, Overlay::Help, Some("tab-4"));
    step(&mut s, Event::Dismiss);
    step(&mut s, Event::Gone("tab-4".into()));
    assert_eq!(turn(&mut s, None), [Effect::Root]);
}

#[test]
fn an_opener_with_no_key_or_the_root_itself_is_the_root_and_none_is_nothing() {
    for (focused, want) in [(Some("#4"), Effect::Root), (Some(SINK), Effect::Root), (None, Effect::Blur)] {
        let mut s = State::default();
        open(&mut s, Overlay::Machines, focused);
        step(&mut s, Event::Dismiss);
        assert_eq!(turn(&mut s, Some("machines-close")), [want], "{focused:?}");
    }
}

#[test]
fn a_second_of_a_kind_takes_the_first_ones_place_and_opener_but_a_question_stacks() {
    let mut s = State::default();
    open(&mut s, Overlay::Palette, Some(BTN));
    // The palette's key pressed again, with the focus in its own field.
    open(&mut s, Overlay::Palette, Some("palette-input"));
    assert_eq!(s.iter().count(), 1);
    step(&mut s, Event::Dismiss);
    assert_eq!(turn(&mut s, None), [Effect::Return(BTN.into())], "the palette's own field is not where it was opened from");
    open(&mut s, confirm(), Some(BTN));
    open(&mut s, confirm(), Some("confirm-cancel"));
    assert_eq!(s.iter().count(), 2, "a second question waits under the first");
}

#[test]
fn closing_one_under_the_top_leaves_the_keyboard_with_the_top_and_asks_for_nothing() {
    let mut s = State::default();
    open(&mut s, Overlay::Help, Some(BTN));
    open(&mut s, confirm(), Some("help-row"));
    step(&mut s, Event::Close { kind: Kind::Help, how: How::Cancelled });
    assert_eq!(s.last().map(Overlay::kind), Some(Kind::Confirm));
    assert!(turn(&mut s, None).is_empty());
}

#[test]
fn an_overlay_that_opens_and_closes_before_the_turn_ends_asks_for_nothing() {
    let mut s = State::default();
    step(&mut s, Event::Open(Overlay::Help));
    step(&mut s, Event::Dismiss);
    assert!(turn(&mut s, Some(BTN)).is_empty(), "it was never shown: nothing moved the keyboard");
}

#[test]
fn closing_what_is_not_open_changes_nothing() {
    let mut s = State::default();
    open(&mut s, Overlay::Help, Some(BTN));
    step(&mut s, Event::Close { kind: Kind::Confirm, how: How::Cancelled });
    assert_eq!(s.iter().count(), 1);
    assert!(turn(&mut s, None).is_empty());
}

#[test]
fn the_help_opens_with_its_search_empty_every_time() {
    let mut s = State::default();
    assert_eq!(step(&mut s, Event::Open(Overlay::Help)), [Effect::ResetHelp]);
    assert_eq!(step(&mut s, Event::Open(Overlay::Help)), [Effect::ResetHelp]);
    assert!(step(&mut s, Event::Open(Overlay::Palette)).is_empty());
}
