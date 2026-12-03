//! The Overview: what the page says of a request from fixed details (`fixture_overview`), the safety of the description (images, links), what a
//! press opens, the modes' keys, the states of a request that is loading, failed or not there, and what the schedule of reads does for the page.
//! The geometry keys (`]c`, `[c`, `gg`, `G`, scrolling) need frames that apply scrolls: `app/tests/change.rs` drives them through the binary.

use super::fixture_overview as fx;
use super::overview::{self, Open};
use super::tests::{press, runtime, scene, without_code_marks};
use crate::state::Rundr;
use rune::{Runtime, Tx};
use rundr_explain::forge::CheckStatus;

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
    overview::OPENED.with(|o| o.borrow().clone())
}

fn forget_opened() {
    overview::OPENED.with(|o| o.borrow_mut().clear());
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
fn the_sanitizer_leaves_a_safe_link_makes_a_bare_https_address_a_link_and_everything_else_text() {
    let s = |src: &str| overview::sanitize(src, "gitlab.com");
    // What stays as it is.
    for same in [
        "plain words",
        "[the notes](https://gitlab.com/acme/rundr/-/wikis/home)",
        "[elsewhere](https://example.com/a?b=c#d)",
        "<https://example.com/x>",
        "`https://example.com/in-code`",
        "```\nhttps://example.com/in-a-fence\n```",
        "# A heading\n\n- [x] done\n- [ ] not\n\n| a | b |\n| - | - |\n| 1 | 2 |\n",
        "an http://example.com address stays plain text",
    ] {
        assert_eq!(s(same), same, "{same:?}");
    }
    // A link whose address may not be opened is its text, with the address after it as code: it is not a link any more.
    assert_eq!(s("[a script](javascript:alert(1))"), "a script (`javascript:alert(1)`)");
    assert_eq!(s("[a file](file:///etc/passwd) and [web](http://example.com/x)"), "a file (`file:///etc/passwd`) and web (`http://example.com/x`)");
    assert_eq!(s("[mail](mailto:a@b.example) [rel](/issues/3) [anchor](#top)"), "mail (`mailto:a@b.example`) rel (`/issues/3`) anchor (`#top`)");
    assert_eq!(s("<javascript:alert(1)>"), "javascript:alert\\(1\\) (`javascript:alert(1)`)");
    assert_eq!(s("[**bold** *and* `code`](ftp://x.example/f)"), "bold and code (`ftp://x.example/f`)", "what is inside the text is read as the text it is");
    assert_eq!(s("[a *star](ftp://x)"), "a \\*star (`ftp://x`)", "and a character that means something is escaped, not obeyed");
    // An image is its alt text and its address.
    assert_eq!(s("![a diagram](https://example.com/d.png)"), "Image: a diagram (`https://example.com/d.png`)");
    assert_eq!(s("![](https://example.com/d.png)"), "Image (`https://example.com/d.png`)");
    assert_eq!(s("![only alt]()"), "Image: only alt");
    assert_eq!(s("![x](https://example.com/d.png \"a title\")"), "Image: x (`https://example.com/d.png`)");
    assert_eq!(s("a ![b](data:image/png;base64,AAAA) c"), "a Image: b (`data:image/png;base64,AAAA`) c");
    assert_eq!(s("[![build](https://ci.example/badge.svg)](https://gitlab.com/acme/rundr)"), "[Image: build (`https://ci.example/badge.svg`)](https://gitlab.com/acme/rundr)", "an image in a link that may be opened leaves the link");
    assert_eq!(s("[![build](https://ci.example/badge.svg)](javascript:alert(1))"), "build (`javascript:alert(1)`)", "the link is not opened and its picture is not wanted");
    // An address with a backtick in it is fenced by more backticks.
    assert!(s("[x](ftp://a`b)").contains("``ftp://a`b``"), "{}", s("[x](ftp://a`b)"));
    // A bare https address is made a link (the kit links none by itself here), without the punctuation that ends a sentence.
    assert_eq!(s("see https://example.com/a."), "see <https://example.com/a>.");
    assert_eq!(s("(https://example.com/a)"), "(<https://example.com/a>)");
    assert_eq!(s("https://example.com/a_b_c, https://example.org/d!"), "<https://example.com/a_b_c>, <https://example.org/d>!");
    assert_eq!(s("https://example.com/x_(y)"), "<https://example.com/x_(y)>", "a bracket that closes one that opened stays");
    assert_eq!(s("xhttps://example.com/a"), "xhttps://example.com/a", "an address starts a word");
    assert_eq!(s("https://user@example.com/a"), "https://user@example.com/a", "an address with a user part is not made a link");
    assert_eq!(s("**https://example.com/a**"), "**<https://example.com/a>**");
    // The result is as safe as it can be made: doing it again changes nothing.
    for src in ["[a](javascript:x) ![b](https://c.example/d.png) https://e.example/f", "see [x](http://y.example) and <https://z.example>"] {
        assert_eq!(s(&s(src)), s(src), "{src:?}");
    }
}

#[test]
fn only_https_may_be_opened_and_the_origins_own_host_is_told_apart() {
    for (url, rule) in [
        ("https://gitlab.com/acme/rundr/-/jobs/4", Open::Origin),
        ("HTTPS://GitLab.com/a", Open::Origin),
        ("https://example.com/a", Open::Https),
        ("https://gitlab.com.evil.example/a", Open::Https),
        ("http://gitlab.com/a", Open::Refused),
        ("javascript:alert(1)", Open::Refused),
        ("file:///etc/passwd", Open::Refused),
        ("ftp://example.com/a", Open::Refused),
        ("//example.com/a", Open::Refused),
        ("/issues/3", Open::Refused),
        ("https://user@example.com/a", Open::Refused),
        ("https://example.com/a b", Open::Refused),
        ("", Open::Refused),
    ] {
        assert_eq!(overview::open_rule(url, "gitlab.com"), rule, "{url:?}");
    }
}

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
    assert!(!s.changes["sp1"].generation.running(), "no key of the Overview starts a run");
}

// ---- the states of the request ---------------------------------------------------------------------------------------------------------

// ---- the header ------------------------------------------------------------------------------------------------------------------------

// ---- the rules of the page --------------------------------------------------------------------------------------------------------------

#[test]
fn checks_are_grouped_in_the_forges_order_with_failing_groups_first_and_those_with_no_group_last_of_their_kind() {
    let mut d = fx::details(0);
    d.checks.clear();
    let c = |name: &str, status: CheckStatus, group: Option<&str>| rundr_explain::forge::Check { name: name.into(), status, url: None, external_url: None, duration: None, group: group.map(str::to_owned) };
    d.checks = vec![c("a", CheckStatus::Passing, Some("one")), c("b", CheckStatus::Failing, Some("two")), c("c", CheckStatus::Unknown, None), c("d", CheckStatus::Running, Some("one")), c("e", CheckStatus::Passing, Some("two"))];
    let groups = overview::grouped(&d);
    let order: Vec<(Option<String>, Vec<&str>)> = groups.iter().map(|g| (g.name.clone(), g.checks.iter().map(|c| c.name.as_str()).collect())).collect();
    assert_eq!(order, [(Some("two".into()), vec!["b", "e"]), (Some("one".into()), vec!["d", "a"]), (Some("Other".into()), vec!["c"])]);
    d.checks.retain(|c| c.group.is_none());
    assert_eq!(overview::grouped(&d).iter().map(|g| g.name.clone()).collect::<Vec<_>>(), [None], "no group names at all: one group with no heading");
    assert_eq!(overview::listed(&d).len(), 1);
}

// ---- D4: the order of the page and the "⋯" menu ---------------------------------------------------------------------------------------

// ---- D5: the colour budget -------------------------------------------------------------------------------------------------------------

