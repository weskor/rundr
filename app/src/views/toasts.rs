//! The toasts: the kit's `Toast` in its `ToastRegion`, laid out as Sonner's stack. Collapsed,
//! the newest is in front and the two behind it peek above, a little smaller, their contents
//! hidden; with the pointer over the stack every toast shows at its own height. The kit's
//! `ToastStack::place` says where each one sits; they spring there.

use crate::state::Rundr;
use rune::{Curve, Cx, Easing, El, Tx, el, icon};
use rune_kit::toast_stack::CONTENT_FADE_SECS;
use rune_kit::{Kit, Toast, ToastRegion};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// The kit's toast width. This, the cover's radius and its fill mirror the kit's `Toast` internals.
const WIDTH: f32 = 320.0;
/// A toast's height until it has been laid out once.
const HEIGHT: f32 = 64.0;

fn key(id: u64) -> String {
    format!("toast-{id}")
}

pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    let stack = s.toasts.stack();
    let height = |id: u64| cx.layout_size(&key(id)).map_or(HEIGHT, |size| size[1]);
    let mut shown = Vec::new();
    let mut reach = 0.0f32;
    for entry in stack.entries().iter().rev() {
        let Some(place) = stack.place(entry.id, height) else { continue };
        if !place.visible {
            continue;
        }
        reach = reach.max(place.lift + place.height);
        let view = &entry.options;
        let id = entry.id;
        let agent = view.agent.clone();
        let mut toast = Toast::new(key(id), view.title.clone()).on_close(move |s: &mut Rundr| s.toasts.dismiss(id));
        if !view.body.is_empty() {
            toast = toast.description(view.body.clone());
        }
        if view.error {
            toast = toast.lead(icon(&ic::CIRCLE_EXCLAMATION, 16.0).color(k.c.danger.fg));
        }
        if let Some(address) = view.show.clone() {
            toast = toast.action(k, "Show terminal", false, move |s: &mut Rundr, tx: &mut Tx| {
                s.toasts.dismiss(id);
                s.run("agent.focus", json!({ "terminal": address }), tx);
            });
        }
        if let Some(address) = view.open.clone() {
            toast = toast.action(k, "Open request", false, move |s: &mut Rundr, _tx: &mut Tx| {
                s.toasts.dismiss(id);
                crate::change::overview::open_url(&address);
            });
        }
        let mut toast = toast
            .build(k)
            .pin(None, None, Some(0.0), Some(0.0))
            .offset(0.0, -place.lift)
            .scale(place.scale)
            .origin(0.5, 0.0)
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                s.toasts.dismiss(id);
                if let Some(a) = &agent {
                    s.run("agent.focus", json!({ "terminal": a }), tx);
                }
            });
        if !place.content {
            toast = toast.h(place.height);
        }
        toast = toast.child(cover(k, !place.content));
        shown.push(toast);
    }
    // Behind first, so the front toast paints and takes presses over the ones peeking out behind it.
    shown.reverse();
    let region = el()
        .key("toast-stack")
        .w(WIDTH)
        .h(reach)
        .on_hover_change(|s: &mut Rundr, over: bool, tx: &mut Tx| s.toasts_hovered(over, tx))
        .children(shown);
    layer.push(ToastRegion::new().toast(region).build(k));
}

/// Hides what a toast behind the front one says: the toast's own surface, fading in as it
/// goes behind and out as it comes forward.
fn cover(k: &Kit, hidden: bool) -> El {
    el().key("cover").absolute(0.0, 0.0).w_full().h_full().radius(8.0).fill(k.c.layer_01).opacity(if hidden { 1.0 } else { 0.0 }).opacity_motion(Curve::tween(CONTENT_FADE_SECS, Easing::EASE)).inert()
}
