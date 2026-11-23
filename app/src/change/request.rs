//! What the Change view says of the space's merge request (found by `requests::Watcher`): its number in the header as a quiet link that opens it
//! in the browser, and a notice under the header when the request is aimed at another branch than the one the view compared the work with.
//! The view itself still compares with what `rundr_explain::change::for_space` says; this only tells.

use crate::requests::targets_elsewhere;
use crate::state::Rundr;
use rune::{Cursor, El, Tx, col, el, row, text};
use rune_kit::Kit;
use rundr_explain::forge::{self, RequestInfo};
use serde_json::json;

/// The request's number (`!565`, `#12`) next to the change's label: a link where the address may be opened (`https://` on the origin's own
/// host), plain text where it may not.
pub fn link(s: &Rundr, space: &str, k: &Kit) -> Option<El> {
    let info = s.request_info(space)?;
    let c = &k.c;
    let words = forge::reference(info);
    let label = text(words.clone()).font(k.ty.small_medium).color(c.text_muted).single_line().a11y_hidden();
    if info.openable_url().is_none() {
        return Some(row().key("change-request").h(20.0).px(4.0).center().child(label));
    }
    let space = space.to_owned();
    let link = row()
        .key("change-request")
        .h(20.0)
        .px(4.0)
        .center()
        .radius(k.radius.sm)
        .hover(c.hover)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(format!("Open {words} in the browser"))
        .child(label)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("request.open", json!({ "space": space }), tx));
    Some(crate::views::tip(link, &request_tip(info)))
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

fn request_tip(info: &RequestInfo) -> String {
    if info.title.is_empty() { forge::summary(info) } else { format!("{} \u{b7} {}", forge::summary(info), info.title) }
}

/// "This request targets develop", when the request's target is not the branch the view compared with (`against`: `origin/main`). A 32 pt strip
/// under the header, as "Newer commits available" is, and for the same reason (the 44 pt header is full at the narrowest window).
pub fn notice(s: &Rundr, space: &str, against: Option<&str>, k: &Kit) -> Option<El> {
    let info = s.request_info(space)?;
    if !targets_elsewhere(against, &info.target_branch) {
        return None;
    }
    let c = &k.c;
    let strip = row()
        .key("change-target")
        .w_full()
        .h(32.0)
        .px(14.0)
        .gap(12.0)
        .center_y()
        .fill(c.layer_01)
        .child(text(format!("This request targets {}", info.target_branch)).font(k.ty.small).color(c.text_muted).truncate().key("change-target-text").min_w(0.0))
        .child(el().key("grow").grow(1.0).min_w(0.0));
    Some(col().key("change-target-strip").w_full().child(strip).child(el().key("change-target-rule").w_full().h(1.0).fill(c.border_weak)))
}
