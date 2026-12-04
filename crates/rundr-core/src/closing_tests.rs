//! The pending closes against the fake core: what a close leaves running, what ends it, and that Undo starts nothing. The window's clock is passed in, the core's is real.

use super::*;
use crate::fake::{self, Fake, Options};
use crate::layout::Axis;
use crate::model::Tab;
use std::time::Duration;

struct Win {
    model: Model,
    core: Arc<Core>,
    live: HashMap<String, Value>,
    secs: u32,
    said: Vec<String>,
    /// The notices up: id, title, words.
    notices: Vec<(u64, String, String)>,
}

impl Window for Win {
    fn model(&self) -> &Model {
        &self.model
    }
    fn model_mut(&mut self) -> &mut Model {
        &mut self.model
    }
    fn keep_secs(&self) -> u32 {
        self.secs
    }
    fn core(&self) -> Option<Arc<Core>> {
        Some(self.core.clone())
    }
    fn live(&self) -> &HashMap<String, Value> {
        &self.live
    }
    fn home(&self) -> String {
        "/home".into()
    }
    fn kill(&self, addresses: &[String]) {
        for a in addresses {
            let _ = self.core.call("terminal.kill", json!({ "terminal": a }));
        }
    }
    fn doomed(&self, addresses: &[String]) -> Vec<String> {
        addresses.to_vec()
    }
    fn spawn(&self, work: Box<dyn FnOnce() -> Option<String> + Send>) {
        assert_eq!(work(), None, "the core took every label");
    }
    fn notice(&mut self, id: u64, title: &str, words: &str, _secs: f64) {
        self.notices.push((id, title.to_owned(), words.to_owned()));
    }
    fn notice_words(&mut self, id: u64, words: &str) -> bool {
        self.notices.iter_mut().find(|n| n.0 == id).is_some_and(|n| std::mem::replace(&mut n.2, words.to_owned()) != words)
    }
    fn notice_close(&mut self, id: u64) {
        self.notices.retain(|n| n.0 != id);
    }
    fn say(&mut self, title: &str, _body: &str) {
        self.said.push(title.to_owned());
    }
    fn prune_views(&mut self) {}
}

/// `sp1`: the tab `tab1` (p1: t1) and the tab `tab2` (p2: t2 beside p3: t3); `sp2` with one tab (p4: t4). Every terminal is running, in the core.
fn world() -> (Win, Fake) {
    let (core, fake) = fake::start(Options::default()).expect("a fake core");
    let mut m = Model::default();
    m.add_space("sp1", "one", "/work", Tab::new("tab1", "a", "p1", "t1"));
    m.add_tab("sp1", Tab::new("tab2", "b", "p2", "t2"));
    m.split("p2", Axis::Row, "p3", "t3");
    m.add_space("sp2", "two", "/other", Tab::new("tab3", "c", "p4", "t4"));
    for (a, space, tab) in [("t1", "sp1", "tab1"), ("t2", "sp1", "tab2"), ("t3", "sp1", "tab2"), ("t4", "sp2", "tab3")] {
        fake.add_terminal(a, &["sh"], "/work", json!({ "herdr.space": space, "herdr.tab": tab }));
    }
    let mut w = Win { model: m, core, live: HashMap::new(), secs: 10, said: vec![], notices: vec![] };
    w.live = listing(&fake);
    (w, fake)
}

fn listing(fake: &Fake) -> HashMap<String, Value> {
    fake.live()["terminals"].as_array().unwrap().iter().map(|r| (r["address"].as_str().unwrap().to_owned(), r.clone())).collect()
}

fn state(fake: &Fake, a: &str) -> String {
    listing(fake).get(a).and_then(|r| r["state"].as_str()).unwrap_or("gone").to_owned()
}

fn label_of(fake: &Fake, a: &str, key: &str) -> Option<String> {
    listing(fake).get(a).and_then(|r| r["labels"][key].as_str().map(str::to_owned))
}

fn ended(fake: &Fake, a: &str) -> bool {
    fake.wait_until(Duration::from_secs(5), |f| state(f, a) != "live")
}

fn parked(fake: &Fake, a: &str) -> bool {
    label_of(fake, a, "rundr.closed").is_some() && label_of(fake, a, "herdr.space").is_none()
}

#[test]
fn what_was_closed_keeps_running_until_the_window_runs_out_and_then_ends() {
    let (mut w, fake) = world();
    close_pane(&mut w, "p3", 0.0);
    assert!(w.model.pane_of("t3").is_none(), "off the screen at once");
    assert!(parked(&fake, "t3"), "parked: no other window places it as a tab of its own");
    assert_eq!(w.notices.len(), 1);
    assert_eq!(w.notices[0].1, "Closed \u{201c}pane\u{201d}");
    let (changed, wake) = turn(&mut w, 5.0);
    assert!(changed, "the notice counts down");
    assert_eq!((w.notices[0].2.as_str(), wake), ("still running for 5 s", Some(6.0)), "in whole seconds, waking at the next one");
    assert_eq!(state(&fake, "t3"), "live", "still running");
    let (changed, wake) = turn(&mut w, 10.5);
    assert!(changed && wake.is_none() && w.notices.is_empty(), "the notice goes with the window and nothing wakes the idle window");
    assert!(ended(&fake, "t3"), "ended when the window ran out");
    assert_eq!(state(&fake, "t2"), "live", "the pane beside it is not touched");
    assert_eq!(turn(&mut w, 11.0), (false, None));
    assert!(!undo(&mut w, None), "Undo after the end puts nothing back: the terminal is gone");
    assert_eq!(w.said, ["Reopen closed"]);
    assert!(w.model.pane_of("t3").is_none());
}

#[test]
fn with_the_window_off_a_close_ends_at_once_as_it_always_did() {
    let (mut w, fake) = world();
    w.secs = 0;
    close_tab(&mut w, "tab2", 0.0);
    assert!(ended(&fake, "t2") && ended(&fake, "t3"));
    assert!(w.model.closed.items().is_empty() && w.notices.is_empty(), "nothing to undo");
}

#[test]
fn a_window_that_quits_during_the_window_ends_what_it_holds_in_its_goodbye() {
    let (mut w, fake) = world();
    close_tab(&mut w, "tab2", 0.0);
    assert_eq!(state(&fake, "t2"), "live");
    let mut bye = Goodbye::default();
    quit(&mut w, &mut bye);
    assert!(bye.start().wait().is_empty(), "the goodbye was done in time");
    assert!(ended(&fake, "t2") && ended(&fake, "t3"));
    assert_eq!(state(&fake, "t1"), "live", "and only what was closed");
}

#[test]
fn a_connection_that_came_back_ends_what_was_pending_and_a_terminal_a_gone_window_left_is_ended_by_the_next() {
    let (mut w, fake) = world();
    close_pane(&mut w, "p3", 0.0);
    lost(&mut w);
    assert!(ended(&fake, "t3"));
    // Another window parked t5 and went: its `rundr.closed` time has passed and no pane shows it, so this window ends it, once.
    fake.add_terminal("t5", &["sh"], "/work", json!({ "rundr.closed": "1000" }));
    fake.add_terminal("t6", &["sh"], "/work", json!({ "rundr.closed": "99999999999999" }));
    w.live = listing(&fake);
    reap(&mut w);
    assert!(ended(&fake, "t5"));
    assert_eq!((state(&fake, "t6"), state(&fake, "t1")), ("live".into(), "live".into()), "not one whose time has not come, nor a terminal that was never parked");
}

#[test]
fn undo_puts_back_the_same_terminals_in_the_same_place_and_starts_nothing() {
    let (mut w, fake) = world();
    let runs = fake.runs().len();
    let was = w.model.tab("tab2").unwrap().root.clone();
    close_tab(&mut w, "tab2", 0.0);
    assert!(parked(&fake, "t2"));
    assert!(undo(&mut w, None));
    assert!(w.notices.is_empty(), "the notice goes");
    assert_eq!(w.model.space("sp1").unwrap().tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["tab1", "tab2"]);
    assert_eq!(w.model.tab("tab2").unwrap().root, was, "the tab, its split and its shares as they were");
    assert_eq!(label_of(&fake, "t3", "herdr.tab").as_deref(), Some("tab2"), "placed again for every window");
    assert_eq!(label_of(&fake, "t3", "rundr.closed"), None);
    assert_eq!(fake.runs().len(), runs, "no program was started");
    assert_eq!(turn(&mut w, 60.0), (false, None), "and nothing ends later");
    assert_eq!((state(&fake, "t2"), state(&fake, "t3")), ("live".into(), "live".into()));
}

#[test]
fn several_closes_stack_newest_first_and_closing_the_same_thing_twice_is_one() {
    let (mut w, _fake) = world();
    close_pane(&mut w, "p3", 0.0);
    close_pane(&mut w, "p3", 1.0);
    assert_eq!(w.model.closed.items().len(), 1, "the pane is not there to close again");
    close_tab(&mut w, "tab1", 2.0);
    assert!(undo(&mut w, None));
    assert!(w.model.tab("tab1").is_some() && w.model.pane_of("t3").is_none(), "the newest first");
    assert!(undo(&mut w, None));
    assert!(w.model.pane_of("t3").is_some());
}

#[test]
fn a_space_comes_back_whole_at_its_place_with_its_terminals() {
    let (mut w, fake) = world();
    close_space(&mut w, "sp1", 0.0);
    assert!(w.model.space("sp1").is_none());
    assert!(parked(&fake, "t1") && parked(&fake, "t3"));
    assert!(undo(&mut w, None));
    assert_eq!(w.model.spaces.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["sp1", "sp2"]);
    assert_eq!(w.model.space("sp1").unwrap().tabs.len(), 2);
    assert_eq!(w.model.all_addresses().len(), 4);
}
