//! The overlay stack's transitions: every state against every event, then what a person sees of them (the keyboard goes back where it was, to the root when that is
//! gone, in order when overlays are nested).

use super::*;
use rundr_testkit::machine_table::{self, Spec, outcome};

const BTN: &str = "sidebar-new";

/// The overlays the table needs, each of the kind its name says: the machine reads nothing of an overlay but its [`Kind`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum Overlay {
    Palette,
    Help,
    Confirm,
}

impl From<&Overlay> for Kind {
    fn from(overlay: &Overlay) -> Kind {
        match overlay {
            Overlay::Palette => Kind::Palette,
            Overlay::Help => Kind::Help,
            Overlay::Confirm => Kind::Confirm,
        }
    }
}

type State = super::State<Overlay>;
type Event = super::Event<Overlay>;
type Layer = super::Layer<Overlay>;

fn confirm() -> Overlay {
    Overlay::Confirm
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
    let layers: Vec<String> = s.layers().map(|l| format!("{:?}<{}", Kind::from(&l.overlay), back_of(&l.back))).collect();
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

