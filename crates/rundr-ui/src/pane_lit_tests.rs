//! The lit headers' machine: every state against every event, written as the table of `docs/architecture.md`. The rows of **Menu** are the harm: the group of the pane whose menu is open
//! stays built whatever the pointer and the keys do, because the menu is anchored on a button of that group.

use crate::pane_lit::{Event, State, step};
use rundr_testkit::machine_table::{self, IGNORED as I, Spec, outcome};

fn label(s: &State) -> String {
    match s {
        State::Rest => "Rest".into(),
        State::Pointer(p) => format!("Pointer({p})"),
        State::Keys(k) => format!("Keys({k})"),
        State::Both { pointer, keys } => format!("Both(p={pointer} k={keys})"),
        State::Menu { pane, under } => format!("Menu({pane} over {})", label(under)),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    step(&mut state, event);
    outcome(&before, &label(&state), &[])
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Rest => "Rest",
        State::Pointer(_) => "Pointer",
        State::Keys(_) => "Keys",
        State::Both { .. } => "Both",
        State::Menu { .. } => "Menu",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Pointer { .. } => "Pointer",
        Event::Keys { .. } => "Keys",
        Event::MenuOpened(_) => "MenuOpened",
        Event::MenuClosed(_) => "MenuClosed",
    }
}

fn s(id: &str) -> String {
    id.to_owned()
}

#[test]
fn every_state_meets_every_event() {
    let menu = |pane: &str, under: State| State::Menu { pane: s(pane), under: Box::new(under) };
    let states = vec![
        ("rest", State::Rest),
        ("pointer-a", State::Pointer(s("a"))),
        ("keys-a", State::Keys(s("a"))),
        ("both", State::Both { pointer: s("a"), keys: s("b") }),
        ("menu-a", menu("a", State::Rest)),
        ("menu-a-pointer-b", menu("a", State::Pointer(s("b")))),
    ];
    let pointer = |pane: &str, inside| Event::Pointer { pane: s(pane), inside };
    let keys = |pane: &str, inside| Event::Keys { pane: s(pane), inside };
    let events = vec![
        ("pointer-in-a", pointer("a", true)),
        ("pointer-in-b", pointer("b", true)),
        ("pointer-out-a", pointer("a", false)),
        ("pointer-out-b", pointer("b", false)),
        ("keys-in-a", keys("a", true)),
        ("keys-in-b", keys("b", true)),
        ("keys-out-a", keys("a", false)),
        ("keys-out-b", keys("b", false)),
        ("open-a", Event::MenuOpened(s("a"))),
        ("open-b", Event::MenuOpened(s("b"))),
        ("close-a", Event::MenuClosed(s("a"))),
        ("close-b", Event::MenuClosed(s("b"))),
    ];
    let order = ["pointer-in-a", "pointer-in-b", "pointer-out-a", "pointer-out-b", "keys-in-a", "keys-in-b", "keys-out-a", "keys-out-b", "open-a", "open-b", "close-a", "close-b"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the lit pane headers",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Rest", "Pointer", "Keys", "Both", "Menu"],
        event_variants: &["Pointer", "Keys", "MenuOpened", "MenuClosed"],
        run,
        table: &table,
    });
}

/// One line per state, its outcomes in the order of the events.
#[rustfmt::skip]
const TABLE: &[(&str, &[&str])] = &[
    ("rest", &["Pointer(a)", "Pointer(b)", I, I, "Keys(a)", "Keys(b)", I, I, "Menu(a over Rest)", "Menu(b over Rest)", I, I]),
    ("pointer-a", &[I, "Pointer(b)", "Rest", I, "Both(p=a k=a)", "Both(p=a k=b)", I, I, "Menu(a over Pointer(a))", "Menu(b over Pointer(a))", I, I]),
    ("keys-a", &["Both(p=a k=a)", "Both(p=b k=a)", I, I, I, "Keys(b)", "Rest", I, "Menu(a over Keys(a))", "Menu(b over Keys(a))", I, I]),
    ("both", &[I, "Both(p=b k=b)", "Keys(b)", I, "Both(p=a k=a)", I, I, "Pointer(a)", "Menu(a over Both(p=a k=b))", "Menu(b over Both(p=a k=b))", I, I]),
    ("menu-a", &["Menu(a over Pointer(a))", "Menu(a over Pointer(b))", I, I, "Menu(a over Keys(a))", "Menu(a over Keys(b))", I, I, I, "Menu(b over Rest)", "Rest", I]),
    ("menu-a-pointer-b", &["Menu(a over Pointer(a))", I, I, "Menu(a over Rest)", "Menu(a over Both(p=b k=a))", "Menu(a over Both(p=b k=b))", I, I, I, "Menu(b over Pointer(b))", "Pointer(b)", I]),
];

/// What the menu is for: its pane's header builds the group at rest, with the pointer far away and the keys elsewhere, until the menu closes, and the header goes back to what the pointer
/// and the keys say then.
#[test]
fn the_pane_whose_menu_is_open_keeps_its_group_until_it_closes() {
    let mut lit = State::Rest;
    step(&mut lit, Event::Pointer { pane: s("a"), inside: true });
    step(&mut lit, Event::MenuOpened(s("a")));
    step(&mut lit, Event::Pointer { pane: s("a"), inside: false });
    step(&mut lit, Event::Keys { pane: s("a"), inside: true });
    step(&mut lit, Event::Keys { pane: s("a"), inside: false });
    assert!(lit.shows("a") && !lit.shows("b"), "a's menu is open: {lit:?}");
    step(&mut lit, Event::MenuClosed(s("a")));
    assert!(!lit.shows("a"), "the pointer and the keys left while the menu was open: {lit:?}");
}
