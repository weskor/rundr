//! Stories: what floats over the window: OpenCode's drawn menus, the toast stack, the dialog presets and the palette's list.

use super::{Ctx, Story};
use rundr_ui::dialog::{self, Spec, cancel, primary};
use crate::views::dialogs::window;
use crate::state::{Overlay, Rundr};
use opencode_ui::dialog::DialogSize;
use opencode_ui::popup::{Item, Menu};
use opencode_ui::style::UI;
use rune::{El, Tx, col, el, row, text};
use rune_theme_opencode::icons as ic;

pub const STORIES: &[Story] = &[
    Story::new("menu", "Menus and overlays", "A drawn menu: rows with icons and keycaps, a check, a submenu, a danger row", menu).setup(open_menu),
    Story::new("toast", "Menus and overlays", "A toast: icon, title, words and its close", toast).setup(one_toast),
    Story::new("toast-stack", "Menus and overlays", "Several toasts: the newest in front", toast).setup(three_toasts),
    Story::new("toast-failure", "Menus and overlays", "A failure: its words, its own button and Copy details", toast).setup(failed_toast),
    Story::new("dialog-normal", "Menus and overlays", "Dialog preset Normal: 480 wide, a confirm with the one filled button", dialog_normal),
    Story::new("dialog-large", "Menus and overlays", "Dialog preset Large: 680 wide, a body and a footer", dialog_large),
    Story::new("dialog-tall", "Menus and overlays", "Dialog preset Tall: a short form that reveals a list", dialog_tall),
    Story::new("palette", "Menus and overlays", "The command palette's list look: search row, groups, rows with keycaps", palette).setup(open_palette),
    Story::new("palette-recording", "Menus and overlays", "The palette's lit command row recording a new shortcut", palette).setup(|s| open_palette_on(s, Recorder::Recording { id: "tab.new".into(), replacing: Some("mod-t".into()), strokes: Vec::new() })),
    Story::new("palette-clash", "Menus and overlays", "The palette asking whether a shortcut another command has may be given over", palette).setup(|s| open_palette_on(s, Recorder::Clash { id: "tab.new".into(), title: "Close tab".into(), key: "Ctrl+W".into(), strokes: Vec::new(), replacing: Some("mod-t".into()) })),
    Story::new("palette-saved", "Menus and overlays", "The palette's command row after a shortcut was saved: its keycaps and what was said", palette).setup(|s| open_palette_on(s, Recorder::Said { at: At::Row("tab.new".into()), line: Line::Done("Ctrl+T is now New tab".into()) })),
];

/// Where the story's menu is opened: under the caption, at the left.
const AT: [f32; 2] = [40.0, 96.0];

fn open_menu(s: &mut Rundr) {
    let sub = Menu::new("Open in").min_width(200.0).item(Item::new("code", "VS Code").checked(true)).item(Item::new("zed", "Zed")).item(Item::new("subl", "Sublime Text"));
    let menu = Menu::new("Space").min_width(260.0)
        .group("rundr \u{b7} main")
        .item(Item::new("files", "Open files").icon(&ic::FILETREE).keycaps(vec!["Ctrl".into(), "Shift".into(), "G".into()]))
        .item(Item::new("worktree", "New worktree\u{2026}").icon(&ic::FORK))
        .submenu_icon("open-in", "Open in", &ic::OPEN_FILE, sub)
        .item(Item::new("checked", "Tell the agent").checked(true))
        .separator()
        .item(Item::new("rename", "Rename").icon(&ic::PENCIL_LINE))
        .item(Item::new("off", "Only for spaces on this computer").enabled(false))
        .item(Item::new("close", "Close space").danger(true));
    s.context_menu(menu, AT, &mut Tx::default(), |_s: &mut Rundr, _picked, _tx: &mut Tx| {});
}

fn menu(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    // The menu is `opencode-ui`'s own, drawn by the window's floating layer; the stage holds what it opened from.
    el().key("story-menu").size(280.0, 28.0).radius(rundr_ui::tokens::radius::CONTROL).fill(ctx.p.layer2).child(text("A space\u{2019}s menu opens at the pointer").font(UI).color(ctx.p.muted))
}

fn one_toast(s: &mut Rundr) {
    s.toast("Sent to Claude Code", "", false, None);
    s.show_queued_toasts();
}

fn three_toasts(s: &mut Rundr) {
    s.toast("Settings saved", "", false, None);
    s.toast("Diagram source copied", "", false, None);
    s.toast_show("Sent to Claude Code", "t1");
    s.show_queued_toasts();
}

fn failed_toast(s: &mut Rundr) {
    s.toast("Couldn\u{2019}t open in Zed", "zed: No such file or directory", true, None);
    s.show_queued_toasts();
}

fn toast(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    el().key("story-toast").size(320.0, 28.0).child(text("Toasts stack at the window\u{2019}s bottom right").font(UI).color(ctx.p.muted))
}

fn confirm_body(ctx: &Ctx, words: &str) -> El {
    text(words.to_owned()).font(UI.lh(20.0)).color(ctx.p.muted).wrap().w_full().key("story-dialog-words")
}

fn dialog_normal(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let spec = Spec::new("story-confirm", "Close space?", DialogSize::Normal, |_: &mut Rundr| {})
        .body(confirm_body(ctx, "Its terminals end. The agents in them stop where they are."))
        .own_keys()
        .button(cancel(p, "story-cancel", "Cancel", |_: &mut Rundr| {}))
        .button(primary(p, "story-ok", "Close space", |_: &mut Rundr, _: &mut Tx| {}));
    layer.extend(dialog::layer(ctx.s, p, window(ctx.s), spec));
    el().key("story-dialog-normal").size(1.0, 1.0)
}

fn dialog_large(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let mut list = col().key("story-large-list").w_full().gap(2.0);
    for (i, name) in ["src/lib.rs", "src/find.rs", "src/git.rs", "tests/find.rs"].into_iter().enumerate() {
        list = list.child(row().key(format!("story-large-row-{i}")).h(32.0).px(8.0).center_y().radius(rundr_ui::tokens::radius::CONTROL).child(text(name).font(UI).color(p.text)));
    }
    let spec = Spec::new("story-large", "Notes of the change", DialogSize::Large, |_: &mut Rundr| {})
        .body(list)
        .own_keys()
        .lead(rundr_ui::buttons::ghost_button(p, "story-clear", "Clear"))
        .button(cancel(p, "story-cancel", "Close", |_: &mut Rundr| {}))
        .button(primary(p, "story-export", "Export notes", |_: &mut Rundr, _: &mut Tx| {}));
    layer.extend(dialog::layer(ctx.s, p, window(ctx.s), spec));
    el().key("story-dialog-large").size(1.0, 1.0)
}

fn dialog_tall(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    let p = ctx.p;
    let field = row().key("story-tall-field").w_full().h(32.0).px(10.0).center_y().radius(rundr_ui::tokens::radius::SMALL).fill(p.layer2).child(text("feature/search-in-files").font(UI).color(p.text));
    let spec = Spec::new("story-tall", "New worktree", DialogSize::Tall, |_: &mut Rundr| {})
        .body(col().key("story-tall-body").w_full().gap(10.0).child(text("Branch name").font(UI).color(p.muted)).child(field).child(confirm_body(ctx, "~/.herdr/worktrees/rundr/feature-search-in-files")))
        .own_keys()
        .button(cancel(p, "story-cancel", "Cancel", |_: &mut Rundr| {}))
        .button(primary(p, "story-create", "Create worktree", |_: &mut Rundr, _: &mut Tx| {}));
    layer.extend(dialog::layer(ctx.s, p, window(ctx.s), spec));
    el().key("story-dialog-tall").size(1.0, 1.0)
}

use rundr_settings::recorder::{At, Line, State as Recorder};

fn open_palette(s: &mut Rundr) {
    s.palette = Default::default();
    s.palette.edit.text = "sp".to_owned();
    s.open_overlay(Overlay::Palette);
}

/// The palette with "new tab" lit and the recorder in `state`.
fn open_palette_on(s: &mut Rundr, state: Recorder) {
    s.palette = Default::default();
    s.palette.edit.text = "new tab".to_owned();
    s.page.shortcuts.rebind = state;
    s.open_overlay(Overlay::Palette);
}

fn palette(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    crate::views::palette::build(ctx.s, ctx.k, layer);
    el().key("story-palette").size(1.0, 1.0)
}
