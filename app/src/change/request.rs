//! What the Change view says of the space's request (found by `requests::Watcher`): its number in the Overview's bar as a quiet link that opens it
//! in the browser, what fails in it, and a neutral "merges into develop" chip in Review's sub-bar (see [`super::notices`]) when the request is aimed at another branch than the one the view compared the work with.
//! The view itself still compares with what `rundr_explain::change::for_space` says; this only tells.

use rundr_change::request::targets_elsewhere;
use crate::state::Rundr;
use rundr_ui::layout::{control, space};
use rune::{Cursor, El, Tx, el, row, text};
use rune_kit::Kit;
use rundr_explain::forge::{self, RequestInfo};
use serde_json::json;

/// What the Overview's bar says of the request: its number (`!565`, `#12`), a link where the address may be opened (`https://` on the origin's own host) and plain text where it may not, then
/// what fails in it as the chip the other views have, or how its checks stand. The link's tooltip names the request's state and adds the checks' figures.
pub fn state(s: &Rundr, space: &str, k: &Kit) -> Option<El> {
    let info = s.request_info(space)?;
    let c = &k.c;
    let words = forge::reference(info);
    let checks = rundr_feature_overview::view::checks_tip(Some(info), s.request_details_of(space));
    let label = text(words.clone()).font(k.ty.small_medium).color(c.text_muted).single_line().a11y_hidden();
    let number = row().key("change-request").h(rundr_ui::tokens::space::HIT).px(space::XS).center();
    let number = if info.openable_url().is_none() {
        number.child(label)
    } else {
        let opening = space.to_owned();
        let link = number
            .radius(k.radius.sm)
            .hover(c.hover)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(format!("Open {words} in the browser"))
            .child(label)
            .on_press(move |s: &mut Rundr, tx: &mut Tx| s.run("request.open", json!({ "space": opening }), tx));
        let tip = request_tip(info, checks.as_deref());
        rundr_ui::widgets::tip(link, &match freshness(s, space) {
            Some(line) => format!("{tip}\n{line}"),
            None => tip,
        })
    };
    let quiet = |words: String| text(words).font(k.ty.small_medium).color(c.text_muted).single_line();
    let after = failing(s, space, k).or_else(|| checks.map(|words| quiet(words).truncate_fade().shrink().min_w(0.0)));
    Some(row().key("change-request-group").gap(space::XS).center_y().min_w(0.0).shrink().child(number).children(after))
}

/// The chip of what fails in the space's request, or none where no check does. Pressing it opens the Overview at the checks.
pub fn failing(s: &Rundr, space: &str, k: &Kit) -> Option<El> {
    failing_words(s, space, s.request_info(space)?).map(|said| chip(k, said))
}

/// How wide [`failing`] is.
pub fn failing_w(s: &Rundr, space: &str, k: &Kit) -> Option<f32> {
    let said = failing_words(s, space, s.request_info(space)?)?;
    Some(6.0 + 6.0 + rune::text::measure(&said, &[], k.ty.small_medium, None).0 + 2.0 * space::XS)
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
        .on_press(move |s: &mut Rundr, tx: &mut Tx| s.run("change.overview", json!({ "section": "checks" }), tx));
    rundr_ui::buttons::leaves_keys(rundr_ui::widgets::tip(chip, "Show the failing checks"))
}

/// What the chip says (`1 failing`, "Failing" before the checks were read), or none where no check fails.
fn failing_words(s: &Rundr, space: &str, info: &RequestInfo) -> Option<String> {
    let failing = match s.request_details_of(space) {
        Some(d) => d.counts().failing,
        None => usize::from(info.checks == forge::Checks::Failing),
    };
    (failing > 0).then(|| if s.request_details_of(space).is_some() { format!("{failing} failing") } else { "Failing".to_owned() })
}

/// `name` (a tab's tooltip) with the space's request after it, where it has one: "Changes \u{b7} !565 \u{b7} Its title".
pub fn said(s: &Rundr, space: &str, name: &str) -> String {
    let Some(info) = s.request_info(space) else { return name.to_owned() };
    [name, &forge::reference(info), &info.title].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" \u{b7} ")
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
