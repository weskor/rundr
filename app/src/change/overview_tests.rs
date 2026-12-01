//! The Overview: what the page says of a request from fixed details (`fixture_overview`), the safety of the description (images, links), what a
//! press opens, the modes' keys, the states of a request that is loading, failed or not there, and what the schedule of reads does for the page.
//! The geometry keys (`]c`, `[c`, `gg`, `G`, scrolling) need frames that apply scrolls: `app/tests/change.rs` drives them through the binary.

use super::fixture_overview as fx;
use super::overview::{self, Item, Open, Section};
use super::tests::{press, runtime, scene, without_code_marks};
use super::{ChangeView, Mode};
use crate::requests::{Detail, Fetch};
use crate::state::Rundr;
use rune::{ElementInfo, Runtime, Tx};
use rundr_explain::forge::{CheckStatus, ForgeError};
use rundr_explain::model::Forge;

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

fn keyed<'a>(els: &'a [ElementInfo], key: &str) -> Vec<&'a ElementInfo> {
    els.iter().filter(|e| e.key.as_deref() == Some(key) && !e.exiting).collect()
}

/// The text of the one element with `key`.
fn said(rt: &Runtime<Rundr>, key: &str) -> String {
    let els = rt.elements();
    let found = keyed(&els, key);
    assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
    found[0].text.clone().unwrap_or_default()
}

/// The text of the one element with `key` inside the element with `container`'s key.
fn said_in(rt: &Runtime<Rundr>, container: &str, key: &str) -> String {
    let marker = format!("/{container}/");
    let els = rt.elements();
    let found: Vec<&ElementInfo> = els.iter().filter(|e| e.key.as_deref() == Some(key) && e.path.contains(&marker)).collect();
    assert_eq!(found.len(), 1, "{container}/{key}: {} elements", found.len());
    found[0].text.clone().unwrap_or_default()
}

/// Every text drawn inside the element with `key`, in tree order.
fn texts_in(rt: &Runtime<Rundr>, key: &str) -> Vec<String> {
    let marker = format!("/{key}/");
    rt.elements().iter().filter(|e| e.path.contains(&marker)).filter_map(|e| e.text.clone()).collect()
}

fn opened() -> Vec<String> {
    overview::OPENED.with(|o| o.borrow().clone())
}

fn forget_opened() {
    overview::OPENED.with(|o| o.borrow_mut().clear());
}

fn toasts(s: &mut Rundr) -> Vec<String> {
    s.pump_toasts(&mut Tx::default());
    s.toasts.stack().entries().iter().map(|e| e.options.title.clone()).collect()
}

// ---- what the page says ----------------------------------------------------------------------------------------------------------------

#[test]
fn the_page_of_a_request_says_its_title_state_who_when_labels_reviewers_description_checks_and_commits() {
    let rt = shown("page", "change-overview");
    assert_eq!(said_in(&rt, "overview-title", "title"), fx::TITLE);
    assert_eq!(said(&rt, "state"), "checks failing", "the sidebar's word for the request");
    assert_eq!(said(&rt, "target"), "merges into develop");
    assert_eq!(said(&rt, "target-differs"), "this view compares with origin/main", "the view compared with another branch than the request's target");
    assert_eq!(said(&rt, "who"), "weskor opened 3d ago \u{b7} updated 2h ago");
    assert_eq!(texts_in(&rt, "overview-labels"), ["bug", "backend", "needs review"]);
    let els = rt.elements();
    let people: Vec<String> = (0..4).map(|n| keyed(&els, &format!("reviewer-{n}"))[0].label.clone().unwrap()).collect();
    assert_eq!(people, ["bo, changes requested", "ana, approved", "di, commented", "cy, pending"], "changes requested first");
    let open = keyed(&els, "overview-open")[0];
    assert_eq!((open.label.as_deref(), open.role), (Some("Open !565 in the browser"), "link"));
    let state = keyed(&els, "state")[0];
    assert_eq!(state.help.as_deref(), Some("3 passing \u{b7} 1 failing \u{b7} 1 running \u{b7} 1 pending \u{b7} 1 skipped \u{b7} 1 cancelled"), "the state word's tooltip is the checks' summary");
}

#[test]
fn the_checks_are_grouped_by_stage_failing_first_with_a_mark_each_and_a_summary_line() {
    let rt = shown("checks", "change-overview");
    let els = rt.elements();
    let rows: Vec<&str> = (0..8).map(|i| keyed(&els, &overview::check_key(i))).map(|r| r[0].label.as_deref().unwrap()).collect();
    assert_eq!(
        rows,
        ["unit, failing", "integration, running", "e2e, pending", "slow, cancelled", "compile, passing", "lint, passing", "preview, skipped", "pages, passing"],
        "the stage with a failing check first, failing, then running, waiting, cancelled; passing last"
    );
    let groups: Vec<String> = (0..4).map(|g| texts_in(&rt, &format!("overview-group-{g}"))[0].clone()).collect();
    assert_eq!(groups, ["test", "build", "deploy", "docs"]);
    // Each row has the mark of its status (its word is the mark's label) and, where it took time, how long.
    let marks: Vec<String> = els.iter().filter(|e| e.key.as_deref() == Some("mark") && e.path.contains("/overview-check-")).filter_map(|e| e.label.clone()).collect();
    assert_eq!(marks, ["failing", "running", "pending", "cancelled", "passing", "passing", "skipped", "passing"]);
    assert_eq!(texts_in(&rt, "overview-check-0"), ["unit", "2m 4s"]);
    assert_eq!(texts_in(&rt, "overview-check-4"), ["compile", "1m 23s"]);
    assert_eq!(texts_in(&rt, "overview-check-2"), ["e2e"], "no time for a check that did not run");
    // The summary line.
    let note = els.iter().find(|e| e.path.contains("/overview-checks-head/") && e.key.as_deref() == Some("note")).unwrap();
    assert_eq!(note.text.as_deref(), Some("3 passing \u{b7} 1 failing \u{b7} 1 running \u{b7} 1 pending \u{b7} 1 skipped \u{b7} 1 cancelled"));
    // A check with an address is a button whose tooltip is the whole address; one with none is not pressable.
    let (unit, e2e, pages) = (keyed(&els, "overview-check-0")[0], keyed(&els, "overview-check-2")[0], keyed(&els, "overview-check-7")[0]);
    assert_eq!((unit.role, unit.help.as_deref()), ("button", Some(fx::UNIT_URL)));
    assert_eq!((pages.role, pages.help.as_deref()), ("button", Some(fx::EXTERNAL_LINK)), "an https address on another host shows its whole address too");
    assert_ne!(e2e.role, "button");
}

#[test]
fn the_commits_of_the_change_are_listed_newest_first_and_the_one_shown_is_marked() {
    let mut s = scene("commits", "change-overview");
    s.change_pick_source("sp1", super::commits::Pick::Commit(super::fixture_commits::B.to_owned()), &mut Tx::default()).unwrap();
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    let els = rt.elements();
    let rows: Vec<String> = els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("overview-commit-"))).filter_map(|e| e.label.clone()).collect();
    assert_eq!(rows, ["c3c3c3c Merge branch 'docs' into header", "b2b2b2b Trim the name and add is_empty", "a1a1a1a Add the header reader"]);
    assert_eq!(texts_in(&rt, "overview-commit-c3c3c3c"), ["c3c3c3c", "merge", "Merge branch 'docs' into header", "2h ago", "+5", "\u{2212}1"]);
    let help = |k: &str| keyed(&els, k)[0].help.clone();
    assert_eq!(help("overview-commit-b2b2b2b").as_deref(), Some("Shown in Review now"), "the commit the view shows");
    assert_eq!(help("overview-commit-a1a1a1a").as_deref(), Some("Show this commit in Review"));
}

#[test]
fn the_description_is_markdown_with_a_table_a_read_only_task_list_and_code() {
    let rt = shown("markdown", "change-overview");
    let els = rt.elements();
    let md: Vec<&ElementInfo> = els.iter().filter(|e| e.path.contains("/overview-markdown/")).collect();
    let all: Vec<&str> = md.iter().filter_map(|e| e.text.as_deref()).collect();
    for wanted in ["What this changes", "Still to do", "Parse the section", "Keep it in the index", "head.rs", "reads the section", "util.rs", "File", "Change", "let section = header.section();"] {
        assert!(all.iter().any(|t| t.contains(wanted)), "{wanted:?} in {all:?}");
    }
    let boxes: Vec<&&ElementInfo> = md.iter().filter(|e| e.role == "checkbox").collect();
    assert_eq!(boxes.iter().map(|b| (b.label.as_deref().unwrap(), b.item_selected, b.focusable)).collect::<Vec<_>>(), [("The parser", true, false), ("The index", true, false), ("The walkthrough's rail", false, false)], "read-only: checked as the source says, never focusable");
}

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
fn a_press_on_a_check_opens_its_address_and_one_with_none_says_so() {
    let mut s = scene("check", "change-overview");
    let mut tx = Tx::default();
    forget_opened();
    s.overview_press("sp1", Item::Check(0), &mut tx);
    s.overview_press("sp1", Item::Check(7), &mut tx);
    assert_eq!(opened(), [fx::UNIT_URL, fx::EXTERNAL_LINK], "the failing check's page, then an external check's");
    assert_eq!(s.changes["sp1"].overview.cursor, Some(Item::Check(7)), "the cursor goes to the row pressed");
    s.overview_press("sp1", Item::Check(2), &mut tx);
    assert_eq!(opened().len(), 2, "e2e has no address");
    assert_eq!(toasts(&mut s), ["e2e"]);
}

#[test]
fn a_press_on_a_commit_shows_it_in_review_and_is_that_commit_s_view() {
    let mut s = scene("commit", "change-overview");
    let mut tx = Tx::default();
    assert_eq!(s.changes["sp1"].mode, Mode::Overview);
    s.overview_press("sp1", Item::Commit(1), &mut tx);
    let v = &s.changes["sp1"];
    assert_eq!(v.mode, Mode::Review, "Review, not the page");
    assert_eq!(v.commit().map(|c| c.sha.as_str()), Some(super::fixture_commits::B), "the second of the list, newest first");
    assert_eq!(s.ui.change["sp1"].mode, Mode::Review);
}

#[test]
fn one_two_and_three_are_the_modes_and_the_mode_is_remembered() {
    let mut s = scene("modes", "change-overview");
    let mut tx = Tx::default();
    assert_eq!(s.ui.change["sp1"].mode, Mode::Overview);
    for (key, mode) in [("2", Mode::Review), ("1", Mode::Walkthrough), ("3", Mode::Overview), ("2", Mode::Review)] {
        assert!(press(&mut s, key, &mut tx), "{key}");
        assert_eq!((s.changes["sp1"].mode, s.ui.change["sp1"].mode), (mode, mode), "{key}");
    }
    // The mode names a command and a palette entry, and a bad one is refused.
    let answer = s.run_as("change.mode", serde_json::json!({ "mode": "overview" }), false, &mut tx);
    assert!(answer["error"].is_null(), "{answer}");
    assert_eq!(s.changes["sp1"].mode, Mode::Overview);
    let refused = s.run_as("change.mode", serde_json::json!({ "mode": "summary" }), false, &mut tx);
    assert!(refused["error"].as_str().unwrap().contains("overview"), "{refused}");
    let refused = s.run_as("change.overview", serde_json::json!({ "section": "nope" }), false, &mut tx);
    assert!(refused["error"].as_str().unwrap().contains("checks"), "{refused}");
}

#[test]
fn in_the_overview_o_opens_the_request_and_the_players_other_keys_are_not_taken() {
    let mut s = scene("o", "change-overview");
    let mut tx = Tx::default();
    forget_opened();
    assert!(press(&mut s, "o", &mut tx));
    assert_eq!(opened(), ["https://gitlab.com/acme/rundr/-/merge_requests/565"], "the same address \"Open request in browser\" opens");
    // l, h, p, r and w belong to the player and to Review: here they do nothing and are left to whoever else wants them.
    for key in ["l", "h", "p", "r", "w"] {
        assert!(!press(&mut s, key, &mut tx), "{key:?} is not the Overview's");
    }
    // Space is the leader here too: it takes the key after it, which does nothing (`space p` is not the Overview's layout key).
    assert!(press(&mut s, " ", &mut tx) && press(&mut s, "p", &mut tx));
    assert_eq!(s.changes["sp1"].seq.pending(), "");
    // The keys of Review's own commands (mark, note, search, selection) are taken and do nothing here: no composer, no search, no panel.
    for key in ["m", "c", "e", "/", "n"] {
        press(&mut s, key, &mut tx);
    }
    let v = &s.changes["sp1"];
    assert!(v.compose.is_none() && !v.search.open && v.panel == super::Panel::None && v.selection.is_none(), "nothing of Review happened");
    assert_eq!((v.mode, v.seq.pending()), (Mode::Overview, String::new()), "and no sequence is left pending");
}

#[test]
fn escape_lets_go_of_a_cursor_on_a_row_and_then_does_nothing() {
    let mut s = scene("escape", "change-overview");
    let mut tx = Tx::default();
    s.changes.get_mut("sp1").unwrap().overview.cursor = Some(Item::Check(1));
    assert!(s.change_peel(&mut tx), "the cursor goes first");
    assert_eq!(s.changes["sp1"].overview.cursor, None);
    assert!(!s.change_peel(&mut tx), "and then there is nothing for Escape to take");
}

#[test]
fn j_and_k_move_the_cursor_over_the_checks_and_then_the_commits_once_it_is_on_a_row_and_enter_acts_on_it() {
    let mut s = scene("cursor", "change-overview");
    let mut tx = Tx::default();
    forget_opened();
    s.changes.get_mut("sp1").unwrap().overview.cursor = Some(Item::Check(6));
    assert!(press(&mut s, "j", &mut tx));
    assert_eq!(s.changes["sp1"].overview.cursor, Some(Item::Check(7)));
    assert!(press(&mut s, "j", &mut tx));
    assert_eq!(s.changes["sp1"].overview.cursor, Some(Item::Commit(0)), "from the last check to the newest commit");
    assert!(press(&mut s, "k", &mut tx));
    assert_eq!(s.changes["sp1"].overview.cursor, Some(Item::Check(7)));
    assert!(press(&mut s, "Enter", &mut tx));
    assert_eq!(opened(), [fx::EXTERNAL_LINK], "Enter on a check opens it");
    s.changes.get_mut("sp1").unwrap().overview.cursor = Some(Item::Commit(2));
    assert!(press(&mut s, "j", &mut tx));
    assert_eq!(s.changes["sp1"].overview.cursor, Some(Item::Commit(2)), "the last row is the end");
    assert!(press(&mut s, "Enter", &mut tx));
    assert_eq!(s.changes["sp1"].mode, Mode::Review);
    assert_eq!(s.changes["sp1"].commit().map(|c| c.sha.as_str()), Some(super::fixture_commits::A));
}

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

fn with_detail(name: &str, detail: Option<Detail>) -> Runtime<Rundr> {
    let mut s = scene(name, "change-overview");
    match detail {
        Some(d) => drop(s.requests.details.insert("sp1".into(), d)),
        None => drop(s.requests.details.remove("sp1")),
    }
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    rt
}

#[test]
fn a_request_that_is_being_read_shows_its_head_and_a_spinner_where_the_description_and_checks_will_be() {
    let rt = with_detail("loading", Some(Detail::new(Fetch::Loading, None)));
    assert_eq!(said_in(&rt, "overview-title", "title"), fx::TITLE, "the watcher's own words are there already");
    assert_eq!(said(&rt, "state"), "checks failing");
    let els = rt.elements();
    assert_eq!(els.iter().filter(|e| e.text.as_deref() == Some("Reading the request\u{2026}")).count(), 2, "the description and the checks wait");
    assert_eq!(keyed(&els, "overview-spinner").len(), 1, "and the Refresh says a read is going on");
    assert!(keyed(&els, "overview-markdown").is_empty());
    assert_eq!(keyed(&els, "overview-commit-c3c3c3c").len(), 1, "the commits do not wait for the forge");
}

#[test]
fn a_read_that_failed_says_why_in_the_forges_words_and_keeps_the_commits() {
    for (error, words) in [
        (ForgeError::MissingCli(Forge::Gitlab), "glab is not installed or not on PATH"),
        (ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into()), "glab is not signed in to gitlab.com (run `glab auth login --hostname gitlab.com`)"),
        (ForgeError::Offline(Forge::Gitlab), "glab could not reach the forge"),
        (ForgeError::NotFound(Forge::Gitlab), "glab could not find that request (or the account cannot see it)"),
    ] {
        let rt = with_detail("failed", Some(Detail::new(Fetch::Failed(error), None)));
        let els = rt.elements();
        assert_eq!(keyed(&els, "overview-error").len(), 2, "the description's place and the checks'");
        let detail: Vec<&str> = els.iter().filter(|e| e.key.as_deref() == Some("detail") && e.path.contains("/overview-error/")).filter_map(|e| e.text.as_deref()).collect();
        assert_eq!(detail, [words, words]);
        assert_eq!(keyed(&els, "overview-commit-b2b2b2b").len(), 1);
    }
}

#[test]
fn details_read_before_a_failure_stay_on_the_page() {
    let mut s = scene("stale", "change-overview");
    s.requests.details.insert("sp1".into(), Detail::new(Fetch::Failed(ForgeError::Offline(Forge::Gitlab)), Some(fx::details(rundr_core::model::now_ms()))));
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    assert_eq!(keyed(&rt.elements(), &overview::check_key(0)).len(), 1);
}

#[test]
fn a_branch_with_no_request_says_so_quietly_names_the_change_by_its_first_commit_and_lists_the_commits() {
    let rt = shown("none", "change-overview-none");
    assert_eq!(said_in(&rt, "overview-title", "title"), "Add the header reader");
    assert_eq!(said(&rt, "overview-none"), "No open request for this branch");
    let body: Vec<String> = texts_in(&rt, "overview-markdown").iter().map(|t| without_code_marks(t)).collect();
    assert!(body.iter().any(|t| t.contains("Reads the section git prints after the second @@")), "{body:?}");
    assert!(body.iter().any(|t| t.contains("the parser keeps it")));
    let els = rt.elements();
    assert!(keyed(&els, "overview-checks").is_empty(), "there are no checks to show");
    assert!(keyed(&els, "overview-open").is_empty());
    assert_eq!(els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("overview-commit-"))).count(), 3);
    // The header has no request link and shows the same modes.
    assert!(keyed(&els, "change-request").is_empty());
}

#[test]
fn a_branch_with_no_request_and_no_body_has_no_description_and_a_failed_look_is_said_in_words() {
    let mut s = scene("none-words", "change-overview-none");
    s.changes.get_mut("sp1").unwrap().change.as_mut().unwrap().commits[0].body.clear();
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    assert_eq!(said(&rt, "overview-no-description"), "No description.");
    // The watcher's own error is the reason there is no request: a missing or logged-out CLI.
    rt.state.requests.details.insert("sp1".into(), Detail::new(Fetch::Failed(ForgeError::NotLoggedIn(Forge::Gitlab, "gitlab.com".into())), None));
    settle(&mut rt);
    assert_eq!(said(&rt, "overview-none"), "glab is not signed in to gitlab.com (run `glab auth login --hostname gitlab.com`)");
    rt.state.requests.details.remove("sp1");
    rt.state.settings.watch_requests = false;
    settle(&mut rt);
    assert_eq!(said(&rt, "overview-none"), "Watching requests is off, so this branch's request is not looked for. Refresh looks once.");
}

#[test]
fn a_merged_request_is_called_merged_and_a_request_with_a_long_description_says_it_was_cut() {
    let mut s = scene("merged", "change-overview");
    let mut d = fx::details(rundr_core::model::now_ms());
    d.state = rundr_explain::forge::RequestState::Merged;
    d.description_cut = true;
    d.conflicts = true;
    s.requests.details.insert("sp1".into(), Detail::new(Fetch::Ready, Some(d)));
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    assert_eq!(said(&rt, "state"), "merged");
    assert_eq!(said(&rt, "conflicts"), "conflicts");
    let note = rt.elements().into_iter().find(|e| e.path.contains("/overview-description-head/") && e.key.as_deref() == Some("note")).and_then(|e| e.text);
    assert_eq!(note.as_deref(), Some("cut at 200 KB"));
}

#[test]
fn with_the_watcher_off_a_refreshed_request_is_drawn_from_its_details_alone() {
    let mut s = scene("off", "change-overview");
    s.requests.found.clear();
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    assert_eq!(said_in(&rt, "overview-title", "title"), fx::TITLE);
    // The state is what the details say: a failing check, a reviewer who wants changes.
    assert_eq!(said(&rt, "state"), "checks failing");
    assert_eq!(keyed(&rt.elements(), "overview-open").iter().filter(|e| e.role == "link").count(), 1, "the details' own address opens");
    assert_eq!(rt.state.request_url("sp1").unwrap(), fx::URL);
}

// ---- the header ------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_header_has_the_three_modes_and_a_failing_count_next_to_the_request_link() {
    let rt = shown("header", "change-overview");
    let els = rt.elements();
    let mode = keyed(&els, "change-mode")[0];
    assert_eq!(mode.help.as_deref(), Some("Mode: 1 Walkthrough, 2 Review, 3 Overview"));
    let segments: Vec<String> = els.iter().filter(|e| e.path.contains("/change-mode/") && e.role == "radio").filter_map(|e| e.label.clone()).collect();
    assert_eq!(segments, ["Walkthrough", "Review", "Overview"]);
    assert_eq!(texts_in(&rt, "change-request-group"), ["!565", "\u{b7}", "1 check failing"]);
    let chip = keyed(&els, "change-request-failing")[0];
    assert_eq!((chip.role, chip.label.as_deref()), ("button", Some("1 check failing: show the checks")));
    let link = keyed(&els, "change-request")[0];
    assert!(link.help.as_deref().unwrap().ends_with("\n3 passing \u{b7} 1 failing \u{b7} 1 running \u{b7} 1 pending \u{b7} 1 skipped \u{b7} 1 cancelled"), "{:?}", link.help);
    assert!(link.help.as_deref().unwrap().starts_with("!565 checks failing \u{b7} Carry the section"));
}

#[test]
fn before_the_checks_were_read_the_header_says_failing_without_a_count_and_with_no_failure_it_has_no_chip() {
    let mut s = scene("chip", "change-overview");
    s.requests.details.remove("sp1");
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    assert_eq!(texts_in(&rt, "change-request-group"), ["!565", "\u{b7}", "failing"]);
    rt.state.requests.found.get_mut("sp1").unwrap().checks = rundr_explain::forge::Checks::Passing;
    settle(&mut rt);
    let els = rt.elements();
    assert!(keyed(&els, "change-request-failing").is_empty() && keyed(&els, "change-request-group").is_empty());
    assert_eq!(keyed(&els, "change-request").len(), 1);
}

#[test]
fn the_overview_has_no_reading_figures_and_the_walkthrough_button_waits_for_the_other_modes() {
    let mut rt = shown("figures", "change-overview");
    let els = rt.elements();
    assert!(keyed(&els, "change-coverage").is_empty() && keyed(&els, "change-files-viewed").is_empty() && keyed(&els, "change-steps-done").is_empty());
    assert_eq!(keyed(&els, "change-request-state").len(), 1, "the Overview's sub-bar has the request's state words");
    rt.state.change_mode(Mode::Review, &mut Tx::default());
    settle(&mut rt);
    assert_eq!(keyed(&rt.elements(), "change-files-viewed").len(), 1, "Review has its figure");
    assert!(keyed(&rt.elements(), "change-request-state").is_empty(), "and the request's words stay in the Overview");
}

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

#[test]
fn ages_and_durations_read_in_the_words_the_rest_of_the_app_uses() {
    assert_eq!(overview::ago(10_000_000, 9_990), "<1m ago");
    assert_eq!(overview::ago(1_000_000_000_000, 1_000_000_000 - 3 * 86_400), "3d ago");
    assert_eq!(overview::took(std::time::Duration::from_secs(42)), "42s");
    assert_eq!(overview::took(std::time::Duration::from_secs(124)), "2m 4s");
    assert_eq!(overview::took(std::time::Duration::from_secs(3720)), "1h 2m");
}

#[test]
fn a_commit_view_shows_the_ranges_overview() {
    let mut s = scene("commit-view", "change-overview");
    let mut tx = Tx::default();
    s.change_pick_source("sp1", super::commits::Pick::Commit(super::fixture_commits::A.to_owned()), &mut tx).unwrap();
    s.changes.get_mut("sp1").unwrap().mode = Mode::Overview;
    let mut rt = runtime(s, (1280.0, 800.0));
    settle(&mut rt);
    let v: &ChangeView = &rt.state.changes["sp1"];
    assert!(v.is_commit());
    let els = rt.elements();
    assert_eq!(els.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("overview-commit-"))).count(), 3, "all of the range's commits, not the commit's own diff");
    assert_eq!(keyed(&els, "overview-commit-a1a1a1a")[0].help.as_deref(), Some("Shown in Review now"));
}

#[test]
fn the_sections_are_named_and_the_section_command_refuses_a_stranger() {
    for (name, section) in [("description", Section::Description), ("checks", Section::Checks), ("commits", Section::Commits)] {
        assert_eq!(Section::parse(name), Some(section));
    }
    assert_eq!(Section::parse("summary"), None);
}

/// Presses the middle of the element with `key`, as the pointer would, and runs the frames after it.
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

/// Sends `key` to the window and runs the frames after it.
fn key(rt: &mut Runtime<Rundr>, key: rune::Key) {
    rt.key(rune::KeyEvent { key, mods: rune::Mods::default() });
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn top_of(rt: &Runtime<Rundr>, key: &str) -> f32 {
    let els = rt.elements();
    let found = keyed(&els, key);
    assert_eq!(found.len(), 1, "{key}: {} elements", found.len());
    found[0].rect[1]
}

// ---- D4: the order of the page and the "⋯" menu ---------------------------------------------------------------------------------------

#[test]
fn the_page_lists_its_sections_head_checks_discussion_description_commits_by_kind_and_the_jumps_go_in_that_order() {
    assert_eq!(Section::ALL, [Section::Checks, Section::Discussion, Section::Description, Section::Commits]);
    for scene in ["change-discussion-overview", "change-overview-passing"] {
        let rt = shown("order", scene);
        let mut order = vec!["overview-head", "overview-checks"];
        if scene == "change-discussion-overview" {
            order.push("overview-discussion");
        }
        order.extend(["overview-description", "overview-commits", "overview-kinds"]);
        let ys: Vec<f32> = order.iter().map(|key| top_of(&rt, key)).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "{scene}: {order:?} are in this order down the page: {ys:?}");
    }
}

#[test]
fn the_checks_are_one_summary_line_while_every_one_passed_and_the_list_while_one_failed_or_runs() {
    let rt = shown("failing", "change-overview");
    let els = rt.elements();
    assert_eq!(keyed(&els, "overview-check-0").len(), 1, "a failing check keeps the list open");
    assert_ne!(keyed(&els, "overview-checks-head")[0].role, "button", "and the heading is no button");
    drop(els);
    let mut rt = shown("passing", "change-overview-passing");
    let els = rt.elements();
    assert!(keyed(&els, "overview-check-0").is_empty() && keyed(&els, "overview-group-0").is_empty(), "every check passed: no list");
    assert_eq!(said_in(&rt, "overview-checks-head", "note"), "8 passing", "the summary line");
    let head = keyed(&els, "overview-checks-head")[0];
    assert_eq!((head.role, head.help.as_deref()), ("button", Some("Show the checks")));
    drop(els);
    // The cursor has no check row to be on: `j` over the page's rows starts at the commits.
    assert_eq!(rt.state.overview_counts("sp1").1, 0, "the page lists no check rows while they are collapsed");
    tap(&mut rt, "overview-checks-head");
    let els = rt.elements();
    assert_eq!(keyed(&els, "overview-check-7").len(), 1, "a press on the heading opens the list");
    assert_eq!(keyed(&els, "overview-checks-head")[0].help.as_deref(), Some("Hide the checks"));
    drop(els);
    assert_eq!(rt.state.overview_counts("sp1").1, 8);
    tap(&mut rt, "overview-checks-head");
    assert!(keyed(&rt.elements(), "overview-check-0").is_empty(), "and closes it again");
    assert!(rt.state.changes["sp1"].overview.cursor.is_none());
}

#[test]
fn the_two_tell_the_agent_items_start_off_and_each_pick_turns_its_own_on_and_off_and_keeps_the_choice_and_the_menu() {
    use crate::requests::tell::Setting;
    use super::overview_view::{MORE, MORE_ENTER, MORE_MENU, MORE_TELL};
    let mut rt = shown("tell-menu", "change-overview");
    let space = |rt: &Runtime<Rundr>| rt.state.tell_setting("sp1");
    // The page has no switch: they are the "⋯" menu's, and the space's right-click menu has them too.
    let els = rt.elements();
    for gone in ["overview-tell", "overview-tell-on", "overview-tell-enter", "overview-tell-on-switch", "overview-tell-enter-switch", "overview-instructions", "overview-instructions-row"] {
        assert!(keyed(&els, gone).is_empty(), "{gone} left the page");
    }
    assert!(els.iter().all(|e| e.role != "switch"), "no switch on the page");
    let more = keyed(&els, MORE)[0];
    assert_eq!((more.label.as_deref(), more.help.as_deref(), more.focused), (Some("More"), Some("Tell the agent and walkthrough instructions"), false), "a button with a tooltip that takes no keys");
    assert!(keyed(&els, MORE_MENU).is_empty(), "closed");
    let refresh = keyed(&els, "overview-refresh")[0].rect;
    assert!(more.rect[0] > refresh[0] && (more.rect[1] - refresh[1]).abs() < 1.0, "next to Refresh, after it");
    drop(els);
    assert_eq!(space(&rt), Setting { on: false, enter: false }, "off until it is turned on");
    tap(&mut rt, MORE);
    assert!(rt.state.change_options_open && has(&rt, MORE_MENU));
    assert_eq!(texts_in(&rt, MORE_MENU).iter().filter(|t| ["Text typed into an agent is an instruction to it.", "Tell the agent", "Press Enter after it", crate::requests::tell::DETAIL, crate::requests::tell::ENTER_DETAIL, "Walkthrough instructions\u{2026}"].contains(&t.as_str())).count(), 6, "the risk, both items with their explanation, and the instructions");
    let els = rt.elements();
    for (item, label) in [(MORE_TELL, "Tell the agent"), (MORE_ENTER, "Press Enter after it")] {
        let found = keyed(&els, item)[0];
        assert_eq!((found.label.as_deref(), found.role), (Some(label), "menuitemcheckbox"));
    }
    drop(els);
    tap(&mut rt, MORE_TELL);
    assert_eq!(space(&rt), Setting { on: true, enter: false });
    assert!(rt.state.change_options_open, "a pick keeps the menu open");
    tap(&mut rt, MORE_ENTER);
    assert_eq!(space(&rt), Setting { on: true, enter: true });
    tap(&mut rt, MORE_TELL);
    assert!(!space(&rt).on, "the first off again");
    assert!(rt.state.change_options_open);
}

#[test]
fn while_the_more_menu_is_open_escape_closes_it_and_a_key_it_does_not_use_closes_it_and_is_the_view_s() {
    use super::overview_view::MORE;
    let mut rt = shown("more-keys", "change-overview");
    tap(&mut rt, MORE);
    assert!(rt.state.change_options_open);
    key(&mut rt, rune::Key::Escape);
    assert!(!rt.state.change_options_open, "Escape closes it");
    assert!(rt.state.changes["sp1"].mode == Mode::Overview, "and nothing else");
    // A key the menu has no use for: the menu closes and the view takes it (`j` moves the cursor from the row it was on).
    rt.state.changes.get_mut("sp1").unwrap().overview.cursor = Some(Item::Check(1));
    tap(&mut rt, MORE);
    assert!(rt.state.change_options_open);
    key(&mut rt, rune::Key::Text("j".into()));
    assert!(!rt.state.change_options_open, "j closes the menu");
    assert_eq!(rt.state.changes["sp1"].overview.cursor, Some(Item::Check(2)), "and is the view's");
    assert!(rt.elements().iter().all(|e| !e.focused), "the keyboard is the view's again");
}

#[test]
fn a_page_with_no_request_still_has_the_menu_for_the_instructions() {
    use super::overview_view::MORE;
    let rt = shown("none-menu", "change-overview-none");
    assert!(has(&rt, MORE), "the instructions are about the repository, not the request");
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    !keyed(&rt.elements(), key).is_empty()
}

// ---- D5: the colour budget -------------------------------------------------------------------------------------------------------------

/// A runtime for `scene` in the dark or the light theme.
fn themed(scene_name: &str, dark: bool) -> (Runtime<Rundr>, &'static rune_kit::Kit) {
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(scene(&format!("colour-{scene_name}"), scene_name), crate::views::view, (1280.0, 800.0), rune::Env::new(dark, 1.0), text);
    settle(&mut rt);
    (rt, rune_theme_opencode::kit(dark))
}

/// Every element of the window whose fill or text colour is one of the kit's warning tokens, as (key, path).
fn warning_elements(rt: &Runtime<Rundr>, k: &rune_kit::Kit) -> Vec<(String, String)> {
    let w = &k.c.warning;
    let mine = [w.icon, w.fg, w.bg, w.border];
    rt.elements()
        .iter()
        .filter(|e| !e.exiting && (mine.contains(&e.fill) || e.text_color.is_some_and(|c| mine.contains(&c))))
        .map(|e| (e.key.clone().unwrap_or_default(), e.path.clone()))
        .collect()
}

/// [`warning_elements`] outside the elements that may carry the warning tokens: the caveat marks (`caveat-*`), "Updated" (`changed`, `tree-changed`) and
/// the sub-bar's notice chips (`change-notices-*`, which are in the caveat style).
fn warning_users(rt: &Runtime<Rundr>, k: &rune_kit::Kit) -> Vec<String> {
    warning_elements(rt, k)
        .into_iter()
        .filter(|(key, path)| !["/caveat-", "/changed", "/tree-changed", "/change-notices-"].iter().any(|ok| path.contains(ok)) && !(key.starts_with("caveat-") || key == "changed" || key == "tree-changed"))
        .map(|(key, path)| format!("{key} ({path})"))
        .collect()
}

#[test]
fn warning_yellow_is_on_caveat_marks_and_updated_only_in_every_main_scene_in_both_themes() {
    let scenes = [
        "change-review", "change-steps", "change-steps-seen", "change-walk", "change-walk-look", "change-read", "change-read-narrow", "change-overview", "change-overview-passing",
        "change-overview-none", "change-discussion", "change-discussion-overview", "change-ticks", "change-caveats", "change-caveats-review", "change-caveats-overview", "change-notes",
        "change-summary", "change-summary-look", "change-commits", "change-stale", "change-stale-walk", "change-split", "change-uncommitted",
    ];
    let known: Vec<&str> = crate::scenes::SCENES.iter().map(|(n, _)| *n).collect();
    for name in scenes {
        assert!(known.contains(&name), "{name} is a scene");
        for dark in [true, false] {
            let (rt, k) = themed(name, dark);
            let users = warning_users(&rt, k);
            assert!(users.is_empty(), "{name} ({}): warning tokens outside a caveat mark or \"Updated\": {users:?}", if dark { "dark" } else { "light" });
            // The scan sees what it is meant to: where the scene draws a caveat mark or "Updated" it finds the warning tokens there.
            if name == "change-caveats-review" {
                assert!(!warning_elements(&rt, k).is_empty(), "the caveat marks of {name} are found");
            }
        }
    }
}

#[test]
fn look_closely_is_neutral_in_the_steps_list_the_read_callout_and_the_scrubber() {
    for dark in [true, false] {
        let (rt, k) = themed("change-walk-look", dark);
        let (c, els) = (&k.c, rt.elements());
        let badge = keyed(&els, "look");
        assert!(!badge.is_empty(), "the steps list has a look badge");
        assert!(badge.iter().all(|e| e.fill == c.layer_02), "the badge is on the second layer, not the warning fill");
        assert!(keyed(&els, "look-words").iter().all(|e| e.text_color == Some(c.text_base)), "its words are the base text");
        let (rt, k) = themed("change-walk-look", dark);
        let (c, els) = (&k.c, rt.elements());
        let dots = keyed(&els, "scrub-look-1");
        let dots = if dots.is_empty() { els.iter().filter(|e| e.key.as_deref().is_some_and(|key| key.starts_with("scrub-look-"))).collect() } else { dots };
        assert!(!dots.is_empty() && dots.iter().all(|e| e.fill == c.icon_base), "the scrubber's dots are the icon ink");
        let (rt, k) = themed("change-read", dark);
        let (c, els) = (&k.c, rt.elements());
        let callout = keyed(&els, "read-look");
        assert!(!callout.is_empty(), "Read has the callout of a look-closely step");
        assert!(callout.iter().all(|e| e.fill == c.layer_02), "the callout is the neutral surface");
        assert!(keyed(&els, "read-look-kind").iter().all(|e| e.text_color == Some(c.text_base)));
    }
}

#[test]
fn an_unresolved_thread_the_unresolved_count_and_a_modified_file_are_neutral() {
    use super::view::Look;
    use crate::settings::ChangeStyle;
    for dark in [true, false] {
        let k = rune_theme_opencode::kit(dark);
        let l = Look::new(k, ChangeStyle::Fill);
        let w = [k.c.warning.icon, k.c.warning.fg, k.c.warning.bg, k.c.warning.border];
        assert_eq!(super::restview::mark_colour(&l, super::tree::Mark::Modified), k.c.text_muted, "M is the muted ink, not the warning's");
        assert!(![l.icon, l.edge, l.muted].iter().any(|c| w.contains(c)), "a thread's bubble and edge are the icon ink and the strong border");
        assert_eq!((l.icon, l.edge), (k.c.icon_base, k.c.border_strong));
        let (rt, _) = themed("change-discussion", dark);
        let els = rt.elements();
        let marks = keyed(&els, "thread-mark");
        assert!(!marks.is_empty(), "the diff has thread bubbles in column A");
        let chip = keyed(&els, "change-discussion-unresolved");
        assert!(chip.len() == 1, "the header says how many are unresolved");
        assert!(rt.elements().iter().filter(|e| e.path.contains("/change-discussion-unresolved/")).all(|e| e.text_color.is_none_or(|c| !w.contains(&c))));
    }
}
