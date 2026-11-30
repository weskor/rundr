//! What the Change view says of the space's request (found by `requests::Watcher`): its number in the header as a quiet link that opens it
//! in the browser, its title, and a neutral "merges into develop" chip in Review's sub-bar (see [`super::notices`]) when the request is aimed at another branch than the one the view compared the work with.
//! The view itself still compares with what `rundr_explain::change::for_space` says; this only tells.

use crate::requests::targets_elsewhere;
use crate::state::Rundr;
use super::layout::{control, space};
use rune::{Cursor, El, Tx, row, text};
use rune_kit::Kit;
use rundr_explain::forge::{self, RequestInfo};
use serde_json::json;

/// The request's number (`!565`, `#12`) next to the change's label: a link where the address may be opened (`https://` on the origin's own
/// host), plain text where it may not. With failing checks it is followed by the count (`!565 · 1 failing`, "failing" before the checks were
/// read), pressable: it opens the Overview at the checks. The link's tooltip names the request's state and adds the checks' figures.
pub fn link(s: &Rundr, space: &str, k: &Kit) -> Option<El> {
    let info = s.request_info(space)?;
    let c = &k.c;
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
        crate::views::tip(link, &request_tip(info, super::overview_view::checks_tip(Some(info), s.request_details_of(space)).as_deref()))
    };
    let Some(said) = failing_words(s, space, info) else { return Some(number) };
    let chip = row()
        .key("change-request-failing")
        .h(control::SMALL)
        .px(space::XS)
        .center()
        .radius(k.radius.sm)
        .hover(c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{said}: show the checks"))
        .child(text(said).font(k.ty.small_medium).color(c.danger.fg).single_line().a11y_hidden())
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.overview", json!({ "section": "checks" }), tx));
    let chip = super::view::leaves_keys(crate::views::tip(chip, "Show the failing checks"));
    Some(row().key("change-request-group").center_y().child(number).child(text("\u{b7}").font(k.ty.small_medium).color(c.text_faint).single_line().a11y_hidden()).child(chip))
}

/// How wide [`link`] takes in the header's row, in points (0 for a space with none): what the header budgets the name group's room with.
/// The number's 4 pt padding either side less the 4 pt it hangs out to the left (its text is on the line, SPEC §4), and for failing checks the dot and the chip's own padding.
pub fn link_width(s: &Rundr, space: &str, k: &Kit) -> f32 {
    let Some(info) = s.request_info(space) else { return 0.0 };
    let width = |words: &str| rune::text::measure(words, &[], k.ty.small_medium, None).0;
    let number = width(&forge::reference(info)) + 2.0 * space::XS - space::XS;
    match failing_words(s, space, info) {
        Some(said) => number + width("\u{b7}") + width(&said) + 2.0 * space::XS,
        None => number,
    }
}

/// What the chip after the request's number says (`1 failing`, "failing" before the checks were read), or none where no check fails.
fn failing_words(s: &Rundr, space: &str, info: &RequestInfo) -> Option<String> {
    let failing = match s.request_details_of(space) {
        Some(d) => d.counts().failing,
        None => usize::from(info.checks == forge::Checks::Failing),
    };
    (failing > 0).then(|| if s.request_details_of(space).is_some() { format!("{failing} {} failing", if failing == 1 { "check" } else { "checks" }) } else { "failing".to_owned() })
}

/// The words of the Changes tab in the tab strip: its label, the request's number (`!565`, `#12`) where the space has a request and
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

/// The request's title, for the header's: from its details where they were read, else the watcher's.
pub fn title(s: &Rundr, space: &str) -> Option<String> {
    let title = s.request_details_of(space).map(|d| d.title.as_str()).filter(|t| !t.is_empty()).or_else(|| s.request_info(space).map(|i| i.title.as_str()));
    title.filter(|t| !t.is_empty()).map(str::to_owned)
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
