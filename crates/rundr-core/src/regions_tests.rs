//! The regions' transitions: every state against every event, and the order F6 walks.

use super::*;
use rundr_testkit::machine_table::{self, Spec, outcome};

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Fresh => "Fresh",
        State::Remembers(_) => "Remembers",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Next { .. } => "Next",
        Event::Prev { .. } => "Prev",
        Event::Leave { .. } => "Leave",
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = state_variant(&s);
    let effects = step(&mut s, e);
    outcome(before, state_variant(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

fn all() -> Vec<Region> {
    Region::ALL.to_vec()
}

fn at(region: Region, key: &str) -> Option<At> {
    Some((region, key.to_owned()))
}

#[rustfmt::skip]
const TABLE: &[(&str, &str, &str)] = &[
    ("fresh", "next from a terminal", "Fresh [Enter(Sidebar)]"),
    ("fresh", "next in the sidebar", "Remembers [Enter(Titlebar)]"),
    ("fresh", "prev from a terminal", "Fresh [Enter(Tips)]"),
    ("fresh", "prev in the sidebar", "Remembers [Enter(Tips)]"),
    ("fresh", "next with no region", "ignored"),
    ("fresh", "leave in the sidebar", "Remembers [Terminal]"),
    ("fresh", "leave from a terminal", "Fresh [Terminal]"),
    ("remembers the titlebar", "next from a terminal", "Remembers [Enter(Sidebar)]"),
    ("remembers the titlebar", "next in the sidebar", "Remembers [Stop(Titlebar, \"t-tab2\")]"),
    ("remembers the titlebar", "prev from a terminal", "Remembers [Enter(Tips)]"),
    ("remembers the titlebar", "prev in the sidebar", "Remembers [Enter(Tips)]"),
    ("remembers the titlebar", "next with no region", "ignored"),
    ("remembers the titlebar", "leave in the sidebar", "Remembers [Terminal]"),
    ("remembers the titlebar", "leave from a terminal", "Remembers [Terminal]"),
];

#[test]
fn every_state_meets_every_event() {
    machine_table::check(Spec {
        what: "the window's regions and what each remembers",
        states: vec![("fresh", State::Fresh), ("remembers the titlebar", State::Remembers(vec![(Region::Titlebar, "t-tab2".into())]))],
        events: vec![
            ("next from a terminal", Event::Next { present: all(), at: None }),
            ("next in the sidebar", Event::Next { present: all(), at: at(Region::Sidebar, "space-sp1") }),
            ("prev from a terminal", Event::Prev { present: all(), at: None }),
            ("prev in the sidebar", Event::Prev { present: all(), at: at(Region::Sidebar, "space-sp1") }),
            ("next with no region", Event::Next { present: Vec::new(), at: None }),
            ("leave in the sidebar", Event::Leave { at: at(Region::Sidebar, "space-sp1") }),
            ("leave from a terminal", Event::Leave { at: None }),
        ],
        state_variant,
        event_variant,
        state_variants: &["Fresh", "Remembers"],
        event_variants: &["Next", "Prev", "Leave"],
        run,
        table: TABLE,
    });
}

// F6 goes round the regions that are on screen, in reading order, whatever order the window lists them in; a region that is not there is skipped.
#[test]
fn f6_walks_the_regions_on_screen_in_reading_order_and_round_the_ends() {
    let mut s = State::Fresh;
    let present = vec![Region::Side, Region::Sidebar, Region::Headers];
    let mut here = None;
    let mut seen = Vec::new();
    for _ in 0..4 {
        // Nothing is remembered before the keyboard has been in a region twice, so every effect is an `Enter` until the walk comes round.
        let go = step(&mut s, Event::Next { present: present.clone(), at: here.take() });
        let region = match go.first() {
            Some(Effect::Enter(r)) => *r,
            Some(Effect::Stop(r, key)) => {
                assert_eq!(key, &format!("stop-{}", r.word()));
                *r
            }
            other => panic!("F6 went nowhere: {other:?}"),
        };
        seen.push(region);
        here = Some((region, format!("stop-{}", region.word())));
    }
    assert_eq!(seen, [Region::Sidebar, Region::Headers, Region::Side, Region::Sidebar]);
}

// A region the keyboard has left is returned to on the stop it had, not on its first one.
#[test]
fn a_region_is_returned_to_on_the_stop_it_was_left_on() {
    let mut s = State::Fresh;
    step(&mut s, Event::Next { present: all(), at: at(Region::Sidebar, "ag-t2") });
    let back = step(&mut s, Event::Prev { present: all(), at: at(Region::Titlebar, "new-tab") });
    assert_eq!(back, [Effect::Stop(Region::Sidebar, "ag-t2".to_owned())]);
}

// Escape from the region the keyboard is in is remembered too: F6 back to it lands where Escape left it.
#[test]
fn escape_remembers_where_it_left() {
    let mut s = State::Fresh;
    assert_eq!(step(&mut s, Event::Leave { at: at(Region::Titlebar, "t-tab3") }), [Effect::Terminal]);
    let go = step(&mut s, Event::Next { present: all(), at: None });
    assert_eq!(go, [Effect::Enter(Region::Sidebar)]);
    let go = step(&mut s, Event::Next { present: all(), at: at(Region::Sidebar, "s") });
    assert_eq!(go, [Effect::Stop(Region::Titlebar, "t-tab3".to_owned())]);
}

// A region is never entered on a control that destroys or hides what was just entered: "Close pane" and "Toggle sidebar" are never the entry stop, whatever the window has selected.
#[test]
fn no_region_is_entered_on_a_control_that_ends_something() {
    let at = Entry { space: Some("sp1"), tab: Some("tab2"), pane: Some("p3") };
    for region in Region::ALL {
        for entry in [at, Entry::default()] {
            let key = entry_key(region, entry);
            assert!(key.as_deref().is_none_or(|k| !k.starts_with("close-") && k != "sidebar-toggle"), "{region:?} is entered on {key:?}");
        }
    }
    assert_eq!(entry_key(Region::Sidebar, at).as_deref(), Some("space-sp1"));
    assert_eq!(entry_key(Region::Headers, at).as_deref(), Some("zoom-p3"));
    assert_eq!(entry_key(Region::Titlebar, at).as_deref(), Some("t-tab2"));
    assert_eq!(entry_key(Region::Sidebar, Entry::default()), None);
}
