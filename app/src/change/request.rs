//! What the Change view says of the space's request (found by `requests::Watcher`): its number in the header as a quiet link that opens it
//! in the browser, its title, and a neutral "merges into develop" chip in Review's sub-bar (see [`super::notices`]) when the request is aimed at another branch than the one the view compared the work with.
//! The view itself still compares with what `rundr_explain::change::for_space` says; this only tells.

use rundr_change::request::targets_elsewhere;
use crate::state::Rundr;
use rundr_ui::layout::{control, space};
use rune::{Cursor, El, Tx, el, row, text};
use rune_kit::Kit;
use rundr_explain::forge::{self, RequestInfo};
use serde_json::json;

/// What of the request the bar says: its number where the panel's tab does not say it (Walkthrough), and what fails in it (`1 failing`), in every mode but the Overview, whose page has both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    /// The number and what fails.
    Both,
    /// What fails only.
    Failing,
    /// Neither.
    Nothing,
}

impl Say {
    fn number(self) -> bool {
        self == Say::Both
    }

    fn failing(self) -> bool {
        self != Say::Nothing
    }
}

/// What the bar says in `mode`: Review has the tab's number and says only what fails; Walkthrough has both; the Overview says neither (the page's Request section and Checks do).
pub fn say(mode: rundr_change::Mode) -> Say {
    match mode {
        rundr_change::Mode::Review => Say::Failing,
        rundr_change::Mode::Walkthrough => Say::Both,
        rundr_change::Mode::Overview => Say::Nothing,
    }
}

/// The request's number (`!565`, `#12`): a link where the address may be opened (`https://` on the origin's own host), plain text where it may not. With failing checks a neutral chip
/// follows it (a danger dot and `1 failing`, "failing" before the checks were read), pressable: it opens the Overview at the checks. The link's tooltip names the request's state and adds
/// the checks' figures. What of the two is drawn is `say`'s.
pub fn link(s: &Rundr, space: &str, k: &Kit, say: Say) -> Option<El> {
    let info = s.request_info(space)?;
    let c = &k.c;
    let failing = say.failing().then(|| failing_words(s, space, info)).flatten();
    if !say.number() {
        return failing.map(|said| chip(k, said));
    }
    let words = forge::reference(info);
    let label = text(words.clone()).font(k.ty.small_medium).color(c.text_muted).single_line().a11y_hidden();
    let number = if info.openable_url().is_none() {
        row().key("change-request").h(control::SMALL).px(space::XS).ml(-space::XS).center().child(label)
    } else {
        let opening = space.to_owned();
        let link = row()
            .key("change-request")
            .h(control::SMALL)
            .px(space::XS)
            .ml(-space::XS)
            .center()
            .radius(k.radius.sm)
            .hover(c.hover)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(format!("Open {words} in the browser"))
            .child(label)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("request.open", json!({ "space": opening }), tx));
        let tip = request_tip(info, rundr_feature_overview::view::checks_tip(Some(info), s.request_details_of(space)).as_deref());
        rundr_ui::widgets::tip(link, &match freshness(s, space) {
            Some(line) => format!("{tip}\n{line}"),
            None => tip,
        })
    };
    let Some(said) = failing else { return Some(number) };
    Some(row().key("change-request-group").center_y().child(number).child(text("\u{b7}").font(k.ty.small_medium).color(c.text_faint).single_line().a11y_hidden()).child(chip(k, said)))
}

/// The chip of what fails: neutral words with the danger hue as a dot (status is never a header's text).
fn chip(k: &Kit, said: String) -> El {
    let c = &k.c;
    let dot = el().key("failing-dot").size(6.0, 6.0).radius(rundr_ui::tokens::radius::round(6.0)).fill(c.danger.icon).a11y_hidden();
    // 20 pt drawn, 24 pt to hit (`widgets::hit_box`).
    let drawn = row().h(control::SMALL).px(space::XS).gap(6.0).center().child(dot).child(text(said.clone()).font(k.ty.small_medium).color(c.text_muted).single_line().a11y_hidden());
    let chip = rundr_ui::widgets::hit_box(drawn, None, control::SMALL, c.hover, c.pressed, k.radius.sm)
        .key("change-request-failing")
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{said}: show the checks"))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.overview", json!({ "section": "checks" }), tx));
    rundr_ui::buttons::leaves_keys(rundr_ui::widgets::tip(chip, "Show the failing checks"))
}

/// How wide [`link`] is (the number, and the chip after it where checks fail), or none where the space has no request.
pub fn width(s: &Rundr, space: &str, k: &Kit, say: Say) -> Option<f32> {
    let info = s.request_info(space)?;
    let said = |words: &str| rune::text::measure(words, &[], k.ty.small_medium, None).0;
    let failing = say.failing().then(|| failing_words(s, space, info)).flatten();
    let chip = |failing: &str| 6.0 + 6.0 + said(failing) + 2.0 * space::XS;
    match (say.number(), failing) {
        (true, Some(failing)) => Some(said(&forge::reference(info)) + space::XS + said("\u{b7}") + chip(&failing)),
        (true, None) => Some(said(&forge::reference(info)) + space::XS),
        (false, Some(failing)) => Some(chip(&failing)),
        (false, None) => None,
    }
}

/// What the chip says (`1 failing`, "Failing" before the checks were read), or none where no check fails.
fn failing_words(s: &Rundr, space: &str, info: &RequestInfo) -> Option<String> {
    let failing = match s.request_details_of(space) {
        Some(d) => d.counts().failing,
        None => usize::from(info.checks == forge::Checks::Failing),
    };
    (failing > 0).then(|| if s.request_details_of(space).is_some() { format!("{failing} failing") } else { "Failing".to_owned() })
}

/// The words of the Changes panel's tab in the side region's strip: its label, the request's number (`!565`, `#12`) where the space has a request and
/// "Changes" where it has none, and its tooltip, which says "Changes" and, for a request, its number and title.
pub fn tab_words(s: &Rundr, space: &str) -> (String, String) {
    match s.request_info(space) {
        Some(info) => {
            let number = forge::reference(info);
            let tip = if info.title.is_empty() { format!("Changes \u{b7} {number}") } else { format!("Changes \u{b7} {number} \u{b7} {}", info.title) };
            (number, tip)
        }
        None => ("Changes".to_owned(), "Changes".to_owned()),
    }
}

fn request_tip(info: &RequestInfo, checks: Option<&str>) -> String {
    let first = if info.title.is_empty() { forge::summary(info) } else { format!("{} \u{b7} {}", forge::summary(info), info.title) };
    match checks {
        Some(line) => format!("{first}\n{line}"),
        None => first,
    }
}

/// How fresh the request shown is, said while the automation engine is the one that polls for this window: "Checked 2 minutes ago by the automation engine. Refresh reads it again."
pub fn freshness(s: &Rundr, space: &str) -> Option<String> {
    if !s.engine_polls() {
        return None;
    }
    let at = s.requests.checked_at(space)?;
    Some(format!("Checked {} by the automation engine. Refresh reads it again.", rundr_ui::when::ago(at, rundr_service::system_now())))
}

/// The notice of the sub-bar's "N commits · vs origin/main" when the request is aimed at another branch than the one the view compared the work with
/// (`against`): the chip's words (`merges into develop`, neutral) and the sentence of its popover. Said, not acted on; the Overview's state line says it too.
pub fn target_words(s: &Rundr, space: &str, against: Option<&str>) -> Option<(String, String)> {
    let info = s.request_info(space)?;
    if !targets_elsewhere(against, &info.target_branch) {
        return None;
    }
    Some((format!("merges into {}", info.target_branch), format!("The request merges into {}; this view compares with {}.", info.target_branch, against.unwrap_or_default())))
}
