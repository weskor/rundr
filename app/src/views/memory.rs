//! A project's lead memory, read-only: `MEMORY.md`, the shared `USER.md` and the daily notes (newest first), rendered with
//! the kit's Markdown. The files are read in `memory.rs`, which reads them again when they change on disk.

use crate::memory::{Doc, Kind};
use crate::state::Rundr;
use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::shell::{ROW_HEIGHT, SidebarRow};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Markdown};
use rune_theme_opencode::icons as ic;

const LIST_W: f32 = 232.0;

pub fn memory(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let size = cx.layout_size("window").unwrap_or([1000.0, 700.0]);
    let width = super::centred(size[0], (size[0] * 0.86).max(640.0).min(size[0] - 16.0).max(480.0));
    let height = (size[1] * 0.88).max(380.0);
    let m = &s.memory;
    let close = IconButton::new(&ic::XMARK_SMALL).variant(IconButtonVariant::GhostMuted).label("Close").on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("memory-close");
    let mut bar = row()
        .key("memory-bar")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .fill(c.surface_base)
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_weak)
        .child(text(format!("Memory \u{b7} {}", s.project_label(&m.project, &m.name))).key("memory-title").font(k.ty.body_medium).color(c.text_base))
        .child(text("What the lead remembers. Read-only: the lead writes it.").font(k.ty.ui).color(c.text_faint).truncate().grow(1.0).min_w(0.0));
    // The action to edit the shown file is offered only where it can be done: an editor is set where the pane would run (the core was asked), in a lead space on this machine.
    if s.can_edit_memory() {
        bar = bar.child(Button::new("Open in editor").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.edit_memory_file(tx)).build(k).key("memory-edit"));
    }
    bar = bar.child(close);
    let group = |title: &str| text(title.to_owned()).font(k.ty.small_medium).color(c.text_faint).px(8.0).pt(10.0).pb(2.0);
    let mut list = col().key("memory-list").w(LIST_W).h_full().px(8.0).py(6.0).border_sides([0.0, 0.0, 1.0, 0.0], c.border_weak).scroll(rune::ScrollSpec { stick_bottom: false });
    let mut last: Option<Kind> = None;
    for d in &m.docs {
        if last != Some(d.kind) {
            last = Some(d.kind);
            list = list.child(group(match d.kind {
                Kind::Memory => "This project",
                Kind::User => "Shared by every lead",
                Kind::Day => "Daily notes",
            }));
        }
        let name = d.name.clone();
        let row_ = SidebarRow::new(d.name.clone())
            .height(ROW_HEIGHT)
            .selected(m.doc().is_some_and(|sel| sel.name == d.name))
            .detail(if d.is_empty() { "empty" } else { "" })
            .on_select(move |s: &mut Rundr, _: &mut Tx| s.memory.selected = name.clone())
            .build(k)
            .key(format!("memory-doc-{}", d.name));
        list = list.child(row_);
    }
    let body = match m.doc() {
        Some(d) => document(k, d),
        None if !m.loaded => col().key("memory-reading").grow(1.0).center().child(text("Reading the notes\u{2026}").font(k.ty.ui).color(c.text_faint)),
        None => col().key("memory-empty").grow(1.0).center().child(text("No lead folder yet: the memory is written once the lead has run.").font(k.ty.ui).color(c.text_faint)),
    };
    let card = col()
        .key("memory")
        .w(width)
        .h(height)
        .radius(k.radius.lg)
        .clip_rounded(k.radius.lg)
        .fill(c.layer_01)
        .motion(k.motion.overlay)
        .role("dialog")
        .label("Lead memory")
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(bar)
        .child(row().w_full().grow(1.0).min_h(0.0).child(list).child(body));
    layer.extend(super::modal(k, "memory", Some((size[1] * 0.06).round()), super::elevate(k, card, &k.elevation.overlay)));
}

fn document(k: &Kit, d: &Doc) -> El {
    let c = &k.c;
    let mut page = col().key("memory-page").w_full().px(28.0).py(20.0).gap(10.0);
    if let Some(n) = &d.notice {
        page = page.child(text(format!("{} {n}", d.name)).key("memory-notice").font(k.ty.small).color(super::review::ink_on(k, c.warning.fg, c.layer_01)).wrap());
    }
    match d.text.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(t) => page = page.child(Markdown::new(t.to_owned()).selectable(true).build(k).key("memory-md")),
        None if d.notice.is_some() => {}
        None => page = page.child(text("Nothing written yet.").key("memory-nothing").font(k.ty.ui).color(c.text_faint)),
    }
    col().key("memory-doc").grow(1.0).min_w(0.0).h_full().scroll(rune::ScrollSpec { stick_bottom: false }).child(page).child(el().h(12.0))
}
