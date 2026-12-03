//! The Overview: what the page says of a request from fixed details (`fixture_overview`), the safety of the description (images, links), what a
//! press opens, the modes' keys, the states of a request that is loading, failed or not there, and what the schedule of reads does for the page.
//! The geometry keys (`]c`, `[c`, `gg`, `G`, scrolling) need frames that apply scrolls: `app/tests/change.rs` drives them through the binary.


use super::tests::{press, runtime, scene, without_code_marks};
use crate::state::Rundr;
use rune::{Runtime, Tx};

/// Runs the frames that follow a change of state (the state was changed behind the window's back: the view is told, as an event would).
fn settle(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn shown(name: &str, which: &str) -> Runtime<Rundr> {
    let mut rt = runtime(scene(name, which), (1280.0, 800.0));
    settle(&mut rt);
    rt
}

fn opened() -> Vec<String> {
    crate::hosts::overview::OPENED.with(|o| o.borrow().clone())
}

fn forget_opened() {
    crate::hosts::overview::OPENED.with(|o| o.borrow_mut().clear());
}

fn toasts(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut Tx::default());
    s.toast_titles()
}

// ---- what the page says ----------------------------------------------------------------------------------------------------------------

#[test]
fn an_image_is_its_alt_text_and_address_as_text_and_nothing_is_asked_for_a_picture() {
    let rt = shown("image", "change-overview");
    let els = rt.elements();
    let image = els.iter().filter(|e| e.path.contains("/overview-markdown/")).filter_map(|e| e.text.as_deref()).find(|t| t.contains("the new header")).expect("the image's alt text");
    assert_eq!(without_code_marks(image), "Image: the new header (https://example.com/header.png)", "the address is in code, which the kit marks as an isolate");
    assert!(!els.iter().any(|e| e.role == "image"), "no picture is drawn, so none was fetched");
}

// ---- the description's links and images ------------------------------------------------------------------------------------------------

#[test]
fn a_link_that_may_not_be_opened_says_so_and_opens_nothing_and_a_safe_one_opens_its_exact_address() {
    let mut s = scene("link", "change-overview");
    forget_opened();
    s.change_open_link("javascript:alert(1)", "gitlab.com");
    s.change_open_link("file:///etc/passwd", "gitlab.com");
    s.change_open_link("http://gitlab.com/a", "gitlab.com");
    assert_eq!(opened(), Vec::<String>::new(), "nothing was opened");
    assert_eq!(toasts(&mut s).len(), 3, "each refusal was said");
    let notes = "https://gitlab.com/acme/rundr/-/wikis/headers";
    s.change_open_link(notes, "gitlab.com");
    s.change_open_link("https://example.com/hooks", "gitlab.com");
    assert_eq!(opened(), [notes, "https://example.com/hooks"]);
}

// ---- presses and keys ------------------------------------------------------------------------------------------------------------------

#[test]
fn tab_is_never_taken_and_no_key_starts_a_generation() {
    let mut s = scene("tab", "change-overview");
    let mut tx = Tx::default();
    assert!(!s.change_key(&rune::KeyEvent { key: rune::Key::Tab, mods: rune::Mods::default() }, &mut tx), "Tab is the window's");
    for key in ["g", "]", "[", "c", "d", "z", "x"] {
        press(&mut s, key, &mut tx);
    }
    assert!(!s.changes["sp1"].lesson.generation.running(), "no key of the Overview starts a run");
}

// ---- the states of the request ---------------------------------------------------------------------------------------------------------

// ---- the header ------------------------------------------------------------------------------------------------------------------------

// ---- D4: the order of the page and the "⋯" menu ---------------------------------------------------------------------------------------

// ---- D5: the colour budget -------------------------------------------------------------------------------------------------------------

