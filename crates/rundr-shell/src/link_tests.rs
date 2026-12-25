use super::*;
use rundr_core::model::Tab;
use rundr_core::terminal::TerminalRecord;
use serde_json::json;

fn model() -> Model {
    let mut model = Model::default();
    model.add_space("s1", "Garden", "/garden", Tab::new("tb1", "Work", "p1", "t1"));
    model.active = Some("s1".into());
    model
}

fn document(model: &Model) -> Document {
    Document::capture(model, None)
}

/// A link whose layout is `model`'s, read at version 1.
fn read(model: &mut Model) -> Link {
    let mut link = Link::new(None);
    let doc = document(model);
    assert!(link.apply(model, "", Outcome::Read(doc, 1)).changed);
    link
}

#[test]
fn a_layout_that_changed_elsewhere_replaces_the_model_and_says_so_only_over_unsent_changes() {
    let mut m = model();
    let mut link = read(&mut m);
    let mut other = model();
    other.space_mut("s1").unwrap().rename("Orchard");
    // Nothing was unsent here: the other screen's layout is shown without a word.
    assert_eq!(link.apply(&mut m, "", Outcome::Read(document(&other), 2)), Applied { changed: true, notices: vec![] });
    assert_eq!(m.space("s1").unwrap().name(), "Orchard");
    // The same version again changes nothing.
    assert_eq!(link.apply(&mut m, "", Outcome::Read(document(&other), 2)), Applied::default());
    // A change of ours that lost against another write is over, and the person hears it.
    m.space_mut("s1").unwrap().rename("Meadow");
    let lost = link.apply(&mut m, "", Outcome::Conflict(document(&other), 3));
    assert!(lost.changed && lost.notices[0].0 == "Layout changed elsewhere", "{lost:?}");
    assert_eq!(m.space("s1").unwrap().name(), "Orchard");
}

#[test]
fn a_layout_that_cannot_be_read_is_told_once_and_takes_no_changes() {
    let mut m = model();
    let mut link = read(&mut m);
    assert!(link.require(None).is_ok());
    let first = link.apply(&mut m, "", Outcome::Blocked("needs an update".into()));
    assert_eq!(first, Applied { changed: false, notices: vec![("Layout unavailable", "This machine: needs an update".into())] });
    assert_eq!(link.apply(&mut m, "", Outcome::Blocked("needs an update".into())), Applied::default());
    assert_eq!(link.require(None), Err("needs an update".into()));
    // A core that only did not answer is not news, and it is asked again.
    let mut link = read(&mut m);
    assert_eq!(link.apply(&mut m, "", Outcome::Unavailable("timed out".into())), Applied::default());
    assert!(!link.available(None) && !link.documents[""].blocked);
    assert!(m.space("s1").is_some(), "the model stays");
}

#[test]
fn a_machine_that_is_gone_takes_its_spaces_and_one_that_is_away_keeps_them() {
    let mut m = model();
    m.add_space("vps/s2", "Shed", "/shed", Tab::new("vps/tb2", "", "vps/p2", "vps/t2"));
    m.space_mut("vps/s2").unwrap().machine = Some("vps".into());
    let mut link = read(&mut m);
    let away = json!({ "machines": [{ "name": "vps", "state": "asleep" }, { "name": "box", "state": "connected", "temporary": true }] });
    assert!(!link.machines_listed(&mut m, &away));
    assert_eq!((link.machines.len(), m.spaces.len()), (1, 2));
    assert_eq!(link.require(Some("vps")), Err("vps is asleep".into()));
    assert!(link.require(Some("box")).is_err());
    assert!(link.machines_listed(&mut m, &json!({ "machines": [] })));
    assert!(m.space("vps/s2").is_none() && m.space("s1").is_some());
}

#[test]
fn the_view_is_written_when_a_layout_is_in_and_only_when_it_changed() {
    let mut m = model();
    let mut written = Vec::new();
    Link::new(None).save_view(&m, |_| panic!("no layout came: what is saved stays"));
    let mut link = read(&mut m);
    link.save_view(&m, |_| false);
    for _ in 0..2 {
        link.save_view(&m, |text| {
            written.push(text.to_owned());
            true
        });
    }
    assert_eq!(written.len(), 1, "a failed write is tried again, a done one is not");
}

#[test]
fn the_core_is_told_where_a_terminal_is_once_and_again_after_a_move_or_a_failure() {
    let mut m = model();
    let mut link = Link::new(None);
    let live: Terminals = [("t1", None), ("t2", Some("t1")), ("t3", None)]
        .into_iter()
        .map(|(a, parent)| (a.to_owned(), TerminalRecord { address: a.into(), parent: parent.map(str::to_owned), ..Default::default() }))
        .collect();
    let mut told = link.tell_where(&m, &live, "/home/me");
    told.sort();
    assert_eq!(told, [("t1".into(), "Garden / Work".into()), ("t2".into(), "Garden / Work".to_owned())], "a sub-agent has its parent's, a terminal without a place none");
    assert!(link.tell_where(&m, &live, "/home/me").is_empty());
    link.where_failed("t2", "Garden / Work");
    assert_eq!(link.tell_where(&m, &live, "/home/me").len(), 1);
    m.tab_mut("tb1").unwrap().rename("Play");
    link.where_failed("t1", "somewhere older");
    assert_eq!(link.tell_where(&m, &live, "/home/me").len(), 2);
}
