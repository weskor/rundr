//! Three things that were cut or said twice: the directory in an excerpt's header (cut from its start with an ellipsis, after the signature and
//! before the name), the file name in a step's row (cut with an ellipsis, after the title has what it needs), and the request's title in the Overview's
//! header (the page says it, 60 pt below). What is drawn in pixels is in `.desk/proof/wave1/polish/`; this is what the elements say.

use super::super::tests::runtime;
use super::excerpt::{fit_dir, Fit};
use super::stepsview::share;
use super::tests::{next, settle};
use crate::state::Rundr;
use rune::{ElementInfo, Runtime};

const DIR: &str = "crates/rundr-explain-engine/src/signature/readers/hunks/headers/lines/regions/";
const NAME: &str = "hunk_signature_reader.rs";
const SIGNATURE: &str = "pub fn read_the_signature_of_a_hunk(text: &str) -> Option<Signature>";

fn elements(rt: &Runtime<Rundr>) -> Vec<ElementInfo> {
    rt.elements()
}

/// The text of the one element of `key` whose path holds `under`.
fn one(els: &[ElementInfo], under: &str, key: &str) -> Option<ElementInfo> {
    let found: Vec<_> = els.iter().filter(|e| e.key.as_deref() == Some(key) && e.path.contains(under)).cloned().collect();
    assert!(found.len() <= 1, "{key} under {under}: {} elements", found.len());
    found.into_iter().next()
}

/// The Play layout of `next-walk` at `size`, its first excerpt quoting `path` with `signature`.
fn play_with(size: (f32, f32), path: &str, signature: &str) -> Runtime<Rundr> {
    let mut s = next("polish-excerpt", "next-walk");
    let ex = &mut s.changes.get_mut("sp1").unwrap().next.ex.list[0];
    ex.path = path.to_owned();
    ex.signature = signature.to_owned();
    settle(&mut s);
    let mut rt = runtime(s, size);
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

// ---- the excerpt's header ------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_long_directory_is_cut_from_its_start_with_an_ellipsis_and_the_name_is_whole() {
    let path = format!("{DIR}{NAME}");
    for size in [(1280.0, 800.0), (760.0, 640.0), (640.0, 600.0)] {
        let rt = play_with(size, &path, SIGNATURE);
        let els = elements(&rt);
        let name = one(&els, "walk-code", "name").expect("the file name");
        assert_eq!(name.text.as_deref(), Some(NAME), "{size:?}: the name is whole");
        assert!(!name.text_cut, "{size:?}: the name is not cut");
        let around = || els.iter().filter(|e| matches!(e.key.as_deref(), Some("walk-code" | "title" | "read-excerpt-0" | "counts" | "open" | "dir" | "name"))).map(|e| (e.key.clone(), e.rect)).collect::<Vec<_>>();
        if let Some(dir) = one(&els, "walk-code", "dir") {
            let words = dir.text.clone().unwrap();
            let rest = words.strip_prefix("\u{2026}/").unwrap_or_else(|| panic!("{size:?}: a directory that does not fit starts with an ellipsis, not {words:?}"));
            assert!(rest.ends_with('/') && DIR.ends_with(&format!("/{rest}")), "{size:?}: whole folders from the end of {DIR}: {words:?}");
            assert!(!dir.text_cut, "{size:?}: the directory is not clipped by the layout");
            assert!(dir.rect[0] + dir.rect[2] <= name.rect[0] + 0.5, "{size:?}: the directory ends before the name starts: {:?}", around());
        }
        let head = one(&els, "walk-code", "title").expect("the title row");
        assert!(name.rect[0] + name.rect[2] <= head.rect[0] + head.rect[2] + 0.5, "{size:?}: the name is inside the title's row");
        assert!(one(&els, "walk-code", "signature").is_none(), "{size:?}: the signature has gone before the directory is cut");
    }
}

#[test]
fn the_signature_is_cut_before_the_directory_and_the_directory_before_the_name() {
    // A short path in a wide window keeps everything: whole directory, the signature in what is left.
    let rt = play_with((1280.0, 800.0), "src/regions/hunk.rs", SIGNATURE);
    let els = elements(&rt);
    assert_eq!(one(&els, "walk-code", "dir").and_then(|e| e.text).as_deref(), Some("src/regions/"));
    assert!(one(&els, "walk-code", "signature").is_some(), "the signature is shown where there is room");
    // The same in a window where the signature does not fit: the signature goes, the directory stays whole.
    let rt = play_with((760.0, 640.0), "src/regions/hunk.rs", SIGNATURE);
    let els = elements(&rt);
    let sig = one(&els, "walk-code", "signature");
    let dir = one(&els, "walk-code", "dir").and_then(|e| e.text);
    assert!(sig.is_some() || dir.as_deref() == Some("src/regions/"), "the directory is cut only after the signature is gone: {dir:?}");
}

#[test]
fn fit_cuts_the_signature_then_the_directory_from_its_start_then_the_directory_and_never_the_name_first() {
    let path = format!("{DIR}{NAME}");
    let wide = fit_dir(&path, SIGNATURE, 2000.0);
    assert_eq!(wide.dir, DIR, "room for everything");
    assert!(wide.signature.is_some_and(|w| w <= 240.0));
    let mut last = f32::MAX;
    let mut seen = Vec::new();
    for room in (60..700).rev().step_by(4) {
        let Fit { dir, signature } = fit_dir(&path, SIGNATURE, room as f32);
        let shown = if dir.is_empty() { 0.0 } else { dir.chars().count() as f32 };
        if signature.is_some() {
            assert_eq!(dir, DIR, "a signature is shown only while the directory is whole (room {room})");
        }
        assert!(shown <= last + 0.5, "the directory only shrinks as the room does (room {room}: {dir:?})");
        last = shown;
        if !dir.is_empty() && dir != DIR {
            assert!(dir.starts_with("\u{2026}/") && dir.ends_with('/'), "{dir:?}");
            assert!(DIR.ends_with(&dir["\u{2026}/".len()..]), "whole folders from the end: {dir:?}");
        }
        if !seen.contains(&dir) {
            seen.push(dir);
        }
    }
    assert!(seen.iter().any(|d| d == "\u{2026}/regions/"), "the last folder is the one that stays longest: {seen:?}");
    assert_eq!(seen.last().map(String::as_str), Some(""), "and then the directory is gone, the name alone is left");
    // A path with no folder has nothing to cut, and one folder is cut whole or not at all (a bare `…/` says nothing).
    assert_eq!(fit_dir("lib.rs", "", 300.0).dir, "");
    assert!(fit_dir("src/lib.rs", "", 20.0).dir.is_empty());
}

// ---- the steps' rows -------------------------------------------------------------------------------------------------------------------------

fn read_with(titles: [&str; 2], file: &str) -> Runtime<Rundr> {
    let mut s = next("polish-steps", "next-read");
    let w = s.changes.get_mut("sp1").unwrap().walkthrough.as_mut().unwrap();
    for (step, title) in w.steps.iter_mut().zip(titles) {
        step.title = title.to_owned();
        step.path = format!("crates/some/src/{file}");
        for e in &mut step.excerpts {
            e.path = step.path.clone();
        }
    }
    settle(&mut s);
    let mut rt = runtime(s, (1280.0, 800.0));
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

#[test]
fn a_steps_file_name_is_cut_with_an_ellipsis_and_the_title_is_cut_last() {
    let long_file = "a_file_whose_name_is_far_too_long_for_a_row_of_the_list.rs";
    // A title that fits with room to spare, and a file name that does not: the file name is what is cut.
    let rt = read_with(["Keep the header", "Carry it in"], long_file);
    let els = elements(&rt);
    let row = |n: usize| super::super::view::step_key(n);
    for n in 0..2 {
        let (title, file) = (one(&els, &row(n), "label").expect("title"), one(&els, &row(n), "file").expect("file name"));
        assert!(title.truncate && file.truncate, "step {n}: both are cut with an ellipsis");
        assert!(!title.text_cut, "step {n}: the title is whole");
        assert!(file.text_cut, "step {n}: the file name is cut");
        let row = one(&els, &row(n), &row(n)).expect("the row");
        assert!(file.rect[0] + file.rect[2] <= row.rect[0] + row.rect[2] + 0.5, "step {n}: the file name ends inside the row");
    }
    // Both long: the title keeps the room, the file name is shorter than it (or left out).
    let long_title = "Keep the section git prints on a hunk header instead of throwing it away";
    let rt = read_with([long_title, long_title], long_file);
    let els = elements(&rt);
    for n in 0..2 {
        let title = one(&els, &row(n), "label").expect("title");
        assert!(title.text_cut, "step {n}: the title is cut when it alone does not fit");
        let file_w = one(&els, &row(n), "file").map_or(0.0, |f| f.rect[2]);
        assert!(title.rect[2] >= file_w, "step {n}: the title ({}) is not narrower than the file name ({file_w})", title.rect[2]);
        let row = one(&els, &row(n), &row(n)).expect("the row");
        assert!(title.rect[0] + title.rect[2] <= row.rect[0] + row.rect[2] + 0.5, "step {n}: the title ends inside the row");
    }
}

#[test]
fn share_gives_the_title_what_it_needs_and_the_file_name_what_is_left() {
    assert_eq!(share(80.0, 60.0, 200.0), (80.0, Some(60.0)), "both fit");
    assert_eq!(share(120.0, 300.0, 200.0), (120.0, Some(80.0)), "the file name is cut to what is left");
    assert_eq!(share(190.0, 300.0, 200.0), (190.0, None), "an ellipsis alone says nothing: the name is left out");
    assert_eq!(share(300.0, 300.0, 200.0), (200.0, None), "a title that needs more has it all");
}

// ---- the Overview's header ---------------------------------------------------------------------------------------------------------------------

#[test]
fn the_overview_header_holds_the_tabs_the_request_and_its_checks_and_not_the_title_the_page_has() {
    for scene in ["next-overview", "next-overview-passing", "next-overview-none"] {
        let rt = {
            let mut rt = runtime(next("polish-overview", scene), (1280.0, 800.0));
            for _ in 0..6 {
                rt.frame(1.0 / 60.0);
            }
            rt
        };
        let els = elements(&rt);
        let page = one(&els, "overview-title", "title").unwrap_or_else(|| panic!("{scene}: the page says what the change is called")).text.expect("words");
        assert!(!page.is_empty());
        let header: Vec<&ElementInfo> = els.iter().filter(|e| e.path.contains("change-header")).collect();
        assert!(header.iter().any(|e| e.key.as_deref() == Some("tab-overview")), "{scene}: the tabs are in the header");
        assert!(header.iter().all(|e| e.key.as_deref() != Some("change-title")), "{scene}: the header has no title element");
        assert!(header.iter().all(|e| e.text.as_deref() != Some(page.as_str())), "{scene}: no text of the header is the title {page:?}");
        if scene != "next-overview-none" {
            assert!(header.iter().any(|e| e.key.as_deref() == Some("change-request")), "{scene}: the request's number stays");
        }
    }
    // The failing check of the Overview scene is said in the header, as before.
    let rt = {
        let mut rt = runtime(next("polish-overview-fail", "next-overview"), (1280.0, 800.0));
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        rt
    };
    let els = elements(&rt);
    assert!(els.iter().any(|e| e.path.contains("change-header") && e.key.as_deref() == Some("change-request-failing")), "what fails in the request is in the header");
}
