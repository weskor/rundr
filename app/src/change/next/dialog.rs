//! The dialogs of the `next` view on OpenCode's presets (`opencode_ui::dialog::DialogSize`, `widgets::modal`, `sheet`): Normal is 480 wide and at most 368 high, Large
//! 680 and 600, and each is at most the window less 64 high with its body scrolling between the title and the footer. The title is 15/530 on 20; the footer is
//! a ghost button for what leaves it as it was and, at the right, the one filled button for what the dialog is for; there are no outlined cards inside. A Normal
//! dialog is `layer1` with 6 pt corners, a larger one `bg_base` with 12 (STUDY 2.7). Under OpenCode's 768 pt breakpoint a dialog is its drawer, the sheet.
//!
//! Escape, the cross and a press outside close a dialog (`El::modal`, which also keeps the keys in it and hands them back to the view when it closes).

use super::frame::{ghost_button, text_button};
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::UI;
use opencode_ui::widgets::{DIALOG_CLOSE, Fit};
use rune::{El, TextStyle, Tx, col, el, icon, row, text};

/// The title: 15 on 20, a little tighter (`dialog.css`).
const TITLE: TextStyle = TextStyle { size: 15.0, weight: 530.0, tracking: -0.13, ..UI }.lh(20.0);
/// The padding round the title, the body and the footer.
pub const PAD: f32 = 16.0;
/// The window's edge is at least this far from a dialog: at most the window less 64 high.
pub const EDGE: f32 = 32.0;

/// What a dialog is made of. `body` is what scrolls; `lead` stands at the footer's left (a ghost action that leaves things as they were, a caption);
/// `buttons` are at its right, the one filled button last. `close` is what Escape, the cross and a press outside do.
pub struct Spec {
    pub key: &'static str,
    pub title: String,
    pub size: DialogSize,
    /// What stays under the title while the body scrolls: a search field.
    pub pinned: Vec<El>,
    pub body: Vec<El>,
    pub lead: Option<El>,
    pub buttons: Vec<El>,
    pub close: fn(&mut Rundr),
    /// The body answers to `j` `k` and the paging keys (a body with no list of its own).
    pub keys: bool,
}

impl Spec {
    pub fn new(key: &'static str, title: impl Into<String>, size: DialogSize, close: fn(&mut Rundr)) -> Spec {
        Spec { key, title: title.into(), size, pinned: Vec::new(), body: Vec::new(), lead: None, buttons: Vec::new(), close, keys: true }
    }

    pub fn pinned(mut self, e: El) -> Spec {
        self.pinned.push(e);
        self
    }

    pub fn body(mut self, e: El) -> Spec {
        self.body.push(e);
        self
    }

    pub fn lead(mut self, e: El) -> Spec {
        self.lead = Some(e);
        self
    }

    pub fn button(mut self, e: El) -> Spec {
        self.buttons.push(e);
        self
    }

    /// The body has a list or a field of its own that keeps those keys.
    pub fn own_keys(mut self) -> Spec {
        self.keys = false;
        self
    }
}

/// The tallest a dialog of `size` is in a window `win_h` high: its preset's height, and never more than the window less 64.
pub fn max_h(size: DialogSize, win_h: f32) -> f32 {
    size.height(win_h).min((win_h - 2.0 * EDGE).max(0.0))
}

/// The cross at the title's end: 20 by 20, 4 pt corners, the muted icon, the hover overlay.
fn cross(p: &Pal, close: fn(&mut Rundr)) -> El {
    el()
        .key("close")
        .size(20.0, 20.0)
        .radius(4.0)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .role("button")
        .label("Close")
        .help("Close")
        .child(icon(&DIALOG_CLOSE, 16.0).color(p.icon_muted))
        .on_press(move |s: &mut Rundr| close(s))
}

/// The dialog `spec` in a window `win` big, as the layer's elements: the scrim and the dialog, or the drawer in a narrow window.
pub fn layer(s: &Rundr, p: &'static Pal, win: [f32; 2], spec: Spec) -> Vec<El> {
    let Spec { key, title, size, pinned, body, lead, buttons, close, keys } = spec;
    let head = row().key("header").w_full().px(PAD).pt(PAD).pb(8.0).gap(12.0).items_start().child(text(title.clone()).font(TITLE).color(p.text).wrap().grow(1.0).shrink().key("title")).child(cross(p, close));
    // The body's own padding is inside the scroll, so the bar sits at the dialog's edge and the gutter comes out of the padding's inside.
    let body = [col().key("dialog-body-pad").w_full().px(PAD).children(body)];
    let body = if keys { super::super::fence::body(s, p, "dialog-body", body) } else { crate::scrolls::area(p, "dialog-body", crate::scrolls::Cue::Body, col().w_full().shrink().min_h(0.0), col().w_full().children(body)) };
    let body = body.shrink().min_h(0.0);
    let lead = match lead {
        Some(l) => row().key("footer-lead").grow(1.0).min_w(0.0).center_y().child(l),
        None => row().key("space").grow(1.0).a11y_hidden(),
    };
    let foot = row().key("footer").w_full().px(PAD).pt(8.0).pb(PAD).gap(8.0).center_y().child(lead).children(buttons);
    let narrow = win[0] < crate::narrow::BREAKPOINT;
    let inner = col().key(format!("{key}-content")).w_full().shrink().min_h(0.0).child(head).children((!pinned.is_empty()).then(|| col().key("dialog-pinned").w_full().px(PAD).pb(8.0).children(pinned))).child(col().key("dialog-scroll").w_full().shrink().min_h(0.0).child(body)).child(foot);
    if narrow {
        return opencode_ui::sheet::sheet::<Rundr>(p, &format!("{key}-sheet"), false, 0.0, win[1], inner, dismiss_top);
    }
    let radius = if size == DialogSize::Normal { 6.0 } else { 12.0 };
    let fill = if size == DialogSize::Normal { p.layer1 } else { p.bg_base };
    let card = inner
        .key(format!("{key}-dialog"))
        .role("dialog")
        .label(title)
        .radius(radius)
        .fill(fill)
        .elevate(p.overlay)
        .max_h(max_h(size, win[1]))
        .clip_rounded(radius)
        .modal(true, close);
    opencode_ui::widgets::sized_modal(key, p, size, Fit::Content, win, card)
}

/// A button of the footer that leaves things as they were ("Cancel", "Close"): a ghost. A dialog that opens on it (a confirmation: Enter does nothing) says so
/// with `.autofocus()`.
pub fn cancel(p: &Pal, key: &'static str, label: &str, press: impl Fn(&mut Rundr) + 'static) -> El {
    ghost_button(p, key, label).on_press(press)
}

/// The one filled button of a dialog: what it is for, named.
pub fn primary(p: &Pal, key: &'static str, label: &str, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    text_button(p, key, label, true).on_press_tx(press)
}

/// What a press on the drawer's scrim does (a `fn`, since the sheet's is): closes the dialog that is open, whichever it is.
fn dismiss_top(s: &mut Rundr, _tx: &mut Tx) {
    if s.send.is_some() {
        s.change_send_dismiss();
    } else if matches!(s.overlays.last(), Some(crate::state::Overlay::NewWorktree)) {
        // Git may be at work in it: it closes when it is not.
        s.worktree_close();
    } else if !s.overlays.is_empty() {
        s.close_overlay();
    } else {
        s.change_dialog_close();
    }
}

impl Rundr {
    /// The dialog of the front view (the agent chooser, the ask prompt, a panel) is closed from outside it: nothing is sent, nothing is chosen.
    pub fn change_dialog_close(&mut self) {
        self.change_ask_dismiss();
        self.change_panel_close();
    }
}
