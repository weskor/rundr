//! The dialogs of the window on OpenCode's presets (`opencode_ui::dialog::DialogSize`, `widgets::modal`, `sheet`): Normal is 480 wide and at most 368 high, Large
//! 680 and 600, and each is at most the window less 64 high with its body scrolling between the title and the footer. The title is 15/530 on 20; the footer is
//! a ghost button for what leaves it as it was and, at the right, the one filled button for what the dialog is for; there are no outlined cards inside. A Normal
//! dialog is `layer1` with 6 pt corners, a larger one `bg_base` with 12 (STUDY 2.7). Under OpenCode's 768 pt breakpoint a dialog is its drawer, the sheet.
//!
//! Escape, the cross and a press outside close a dialog (`El::modal`, which also keeps the keys in it and hands them back to the view when it closes).
//!
//! The window's state is the dialog's [`DialogHost`]: the one place a handler runs on, so the functions here are generic over it (`Spec<H>`, `layer::<H>`); a caller
//! names no type, its closures do (`|s: &mut Rundr| …`).

use crate::buttons::{danger_button, ghost_button, text_button};
use crate::scrolls;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::widgets::{DIALOG_CLOSE, Fit};
use rune::{El, Key, KeyEvent, TextStyle, Tx, col, icon, row, text};
use std::cell::Cell;
use std::rc::Rc;

/// The title: 15 on 20, a little tighter (`dialog.css`).
const TITLE: TextStyle = crate::tokens::ty::TITLE;
/// The padding round the title, the body and the footer.
pub const PAD: f32 = 16.0;
/// The window's edge is at least this far from a dialog: at most the window less 64 high.
pub const EDGE: f32 = 32.0;
/// OpenCode's breakpoint: under this many points of window width a dialog is the sheet, and the window is narrow (`narrow`).
pub const BREAKPOINT: f32 = 768.0;
/// How far `j`, `k` and the arrows scroll a body: a list row (`layout::row::LIST`, the scale's, is this).
pub const LIST_ROW: f32 = 28.0;

/// What a dialog needs of the window.
pub trait DialogHost: 'static {
    /// Where the scroll of the dialog's body that answers to the keys is: its offset, how far it can go and how tall it shows.
    fn dialog_scroll(&self) -> Rc<Cell<[f32; 3]>>;

    /// The window's size in layout points (zoom taken out): what a dialog fits itself to.
    fn window_size(&self) -> [f32; 2];

    /// What a press on the drawer's scrim does (the sheet's is a plain function): closes the dialog that is open, whichever it is.
    fn dismiss_top(&mut self);
}

/// What a dialog is made of. `body` is what scrolls; `lead` stands at the footer's left (a ghost action that leaves things as they were, a caption);
/// `buttons` are at its right, the one filled button last. `close` is what Escape, the cross and a press outside do.
pub struct Spec<H> {
    pub key: &'static str,
    pub title: String,
    pub size: DialogSize,
    /// What stays under the title while the body scrolls: a search field.
    pub pinned: Vec<El>,
    pub body: Vec<El>,
    pub lead: Option<El>,
    pub buttons: Vec<El>,
    pub close: fn(&mut H),
    /// The body answers to `j` `k` and the paging keys (a body with no list of its own).
    pub keys: bool,
    /// The confirm that destroys, when this is one ([`Spec::destroys`]).
    destroys: Option<Destroys<H>>,
}

/// A confirm that destroys ([`Spec::destroys`]): the dialog with its two buttons, which takes no further button (there is no `button` here: a second filled button, or a second Cancel, cannot be added).
/// [`layer`] takes it as it takes a [`Spec`].
pub struct Confirm<H>(Spec<H>);

impl<H> Confirm<H> {
    /// What stays under the title while the body scrolls.
    pub fn pinned(mut self, e: El) -> Confirm<H> {
        self.0.pinned.push(e);
        self
    }

    pub fn body(mut self, e: El) -> Confirm<H> {
        self.0.body.push(e);
        self
    }

    pub fn lead(mut self, e: El) -> Confirm<H> {
        self.0.lead = Some(e);
        self
    }

    /// The body has a list or a field of its own that keeps those keys.
    pub fn own_keys(mut self) -> Confirm<H> {
        self.0.keys = false;
        self
    }
}

impl<H> From<Confirm<H>> for Spec<H> {
    fn from(confirm: Confirm<H>) -> Spec<H> {
        confirm.0
    }
}

/// The two buttons of a confirm that destroys: their keys and words and what the second does.
struct Destroys<H> {
    cancel_key: &'static str,
    cancel: String,
    action_key: &'static str,
    action: String,
    press: Press<H>,
}

/// What a button's press does.
type Press<H> = Box<dyn Fn(&mut H, &mut Tx)>;

impl<H> Spec<H> {
    pub fn new(key: &'static str, title: impl Into<String>, size: DialogSize, close: fn(&mut H)) -> Spec<H> {
        Spec { key, title: title.into(), size, pinned: Vec::new(), body: Vec::new(), lead: None, buttons: Vec::new(), close, keys: true, destroys: None }
    }

    pub fn pinned(mut self, e: El) -> Spec<H> {
        self.pinned.push(e);
        self
    }

    pub fn body(mut self, e: El) -> Spec<H> {
        self.body.push(e);
        self
    }

    pub fn lead(mut self, e: El) -> Spec<H> {
        self.lead = Some(e);
        self
    }

    pub fn button(mut self, e: El) -> Spec<H> {
        self.buttons.push(e);
        self
    }

    /// The footer of a confirm that **destroys** something (deletes, discards, closes what is running) or acts on what its own dialog calls risky (a link whose text is not its address, a paste
    /// with control characters): Cancel, which Enter and the first focus land on and which does what Escape does (`close`), then the one danger button, which `press` answers. This is the only way a
    /// danger button is made: a dialog that destroys cannot open on its action. Keys: `(cancel's, the action's)`. Every other confirm is [`primary`].
    pub fn destroys(mut self, keys: (&'static str, &'static str), cancel: &str, action: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> Confirm<H> {
        debug_assert!(self.buttons.is_empty(), "a confirm that destroys has its buttons from `destroys` alone: Cancel, then the danger button");
        self.destroys = Some(Destroys { cancel_key: keys.0, cancel: cancel.to_owned(), action_key: keys.1, action: action.to_owned(), press: Box::new(press) });
        Confirm(self)
    }

    /// The body has a list or a field of its own that keeps those keys.
    pub fn own_keys(mut self) -> Spec<H> {
        self.keys = false;
        self
    }
}

/// The tallest a dialog of `size` is in a window `win_h` high: its preset's height, and never more than the window less 64.
pub fn max_h(size: DialogSize, win_h: f32) -> f32 {
    size.height(win_h).min((win_h - 2.0 * EDGE).max(0.0))
}

/// The cross at the title's end: 20 by 20 with a 24 pt hit area, 4 pt corners, the muted icon, the hover overlay.
fn cross<H: 'static>(p: &Pal, close: fn(&mut H)) -> El {
    crate::widgets::hit_box(icon(&DIALOG_CLOSE, 16.0).color(p.icon_muted), Some(20.0), 20.0, p.hover, p.pressed, crate::tokens::radius::SMALL).key("close").role("button").label("Close").help("Close").on_press(move |s: &mut H| close(s))
}

/// A footer button of a dialog takes the keyboard (Tab reaches it, Space presses it, the focus ring shows): a dialog has no other way to say "keep things as they are"
/// from the keys, and a hand-built button takes no focus unless it is told to. A view's own buttons leave the keys with the view (`buttons::leaves_keys`); a dialog's do not.
pub fn focusable(p: &Pal, button: El) -> El {
    use opencode_ui::focus::FocusExt as _;
    button.focusable(true).preserve_focus_on_press(false).focus_default(p)
}

/// The dialog `spec` in a window `win` big, as the layer's elements: the scrim and the dialog, or the drawer in a narrow window.
pub fn layer<H: DialogHost>(s: &H, p: &'static Pal, win: [f32; 2], spec: impl Into<Spec<H>>) -> Vec<El> {
    let spec = spec.into();
    let Spec { key, title, size, pinned, body, lead, mut buttons, close, keys, destroys } = spec;
    if let Some(Destroys { cancel_key, cancel: cancel_label, action_key, action, press }) = destroys {
        // The keyboard starts on Cancel, and a person must see that before pressing Enter: its ring shows whenever it has the focus, however the dialog was opened (a keyboard-only ring would
        // stay hidden after the press that opened the dialog).
        let ring = (opencode_ui::focus::WIDTH, opencode_ui::focus::OFFSET, opencode_ui::focus::color(p));
        buttons.push(focusable(p, cancel::<H>(p, cancel_key, &cancel_label, move |s: &mut H| close(s))).focus_within_ring(ring.0, ring.1, ring.2).autofocus());
        buttons.push(focusable(p, danger_button(p, action_key, &action).on_press_tx(press)));
    }
    let head = row().key("header").w_full().px(PAD).pt(PAD).pb(8.0).gap(12.0).items_start().child(text(title.clone()).font(TITLE).color(p.text).wrap().grow(1.0).shrink().key("title")).child(cross(p, close));
    // The body's own padding is inside the scroll, so the bar sits at the dialog's edge and the gutter comes out of the padding's inside.
    let body = [col().key("dialog-body-pad").w_full().px(PAD).children(body)];
    let body = if keys { self::body(s, p, "dialog-body", body) } else { scrolls::area(p, "dialog-body", scrolls::Cue::Body, col().w_full().shrink().min_h(0.0), col().w_full().children(body)) };
    let body = body.shrink().min_h(0.0);
    let lead = match lead {
        Some(l) => row().key("footer-lead").grow(1.0).min_w(0.0).center_y().child(l),
        None => row().key("space").grow(1.0).a11y_hidden(),
    };
    let foot = row().key("footer").w_full().px(PAD).pt(8.0).pb(PAD).gap(8.0).center_y().child(lead).children(buttons);
    let narrow = win[0] < BREAKPOINT;
    let inner = col()
        .key(format!("{key}-content"))
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(head)
        .children((!pinned.is_empty()).then(|| col().key("dialog-pinned").w_full().px(PAD).pb(8.0).children(pinned)))
        .child(body)
        .child(foot);
    if narrow {
        return opencode_ui::sheet::sheet::<H>(p, &format!("{key}-sheet"), false, 0.0, win[1], inner, dismiss_top::<H>);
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
/// with `.autofocus()`; a confirm that destroys has it from [`Spec::destroys`].
pub fn cancel<H: 'static>(p: &Pal, key: &'static str, label: &str, press: impl Fn(&mut H) + 'static) -> El {
    ghost_button(p, key, label).on_press(press)
}

/// The one filled button of a dialog: what it is for, named. It is the neutral contrast fill, never the accent blue (`buttons::text_button`); the confirm that destroys is [`Spec::destroys`].
pub fn primary<H: 'static>(p: &Pal, key: &'static str, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    text_button(p, key, label, true).on_press_tx(press)
}

/// The primary of a dialog while it cannot be pressed (the form is not valid yet): `layer2` with `faint` words, so it reads as what it is and not as a dimmed button to press.
pub fn primary_off(p: &Pal, key: &'static str, label: &str) -> El {
    let c = crate::tokens::colors(p.dark);
    row().key(key).h(crate::tokens::space::H_CONTROL).px(11.0).radius(crate::tokens::radius::CONTROL).center().fill(c.layer2).role("button").label(label.to_owned()).disabled(true).child(text(label.to_owned()).font(crate::tokens::ty::UI_MED).color(c.faint))
}

/// What a press on the drawer's scrim does: the host's.
fn dismiss_top<H: DialogHost>(s: &mut H, _tx: &mut Tx) {
    s.dismiss_top();
}

// ---- the keys of a dialog's body ----------------------------------------------------------------------------------------------------------------------

/// A scrolling body, keyed `key`, that holds `children` and answers to the keys: a focusable scroll that takes the keyboard when the dialog opens and answers to `j`
/// `k`, the arrows, `space`, Page Up and Page Down, Home and End. For a dialog with no list of its own; a dialog whose list has a selection (the notes, the summary, the
/// agents) keeps `j` and `k` for that.
pub fn body<H: DialogHost>(s: &H, p: &Pal, key: &'static str, children: impl IntoIterator<Item = El>) -> El {
    let seen = s.dialog_scroll();
    let at = s.dialog_scroll();
    let hand = move |_: &mut H, ev: &KeyEvent, tx: &mut Tx| keys(&at, ev, tx, key);
    let viewport = col().w_full().shrink().min_h(0.0).focusable(true).autofocus().on_scroll_offset(move |pos: rune::ScrollPos| seen.set([pos.offset[1], pos.max[1], pos.viewport[1]])).on_key(hand);
    scrolls::area(p, key, scrolls::Cue::Body, viewport, col().w_full().children(children))
}

/// The keys of [`body`]: where it goes, and whether the key was one of those.
fn keys(scroll: &Cell<[f32; 3]>, ev: &KeyEvent, tx: &mut Tx, key: &str) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo {
        return false;
    }
    let [at, max, view] = scroll.get();
    let page = (view * 0.9).max(LIST_ROW);
    let to = match &ev.key {
        Key::Down => at + LIST_ROW,
        Key::Up => at - LIST_ROW,
        Key::PageDown => at + page,
        Key::PageUp => at - page,
        Key::Home => 0.0,
        Key::End => max,
        Key::Text(t) if !ev.mods.shift => match t.as_str() {
            "j" => at + LIST_ROW,
            "k" => at - LIST_ROW,
            " " => at + page,
            _ => return false,
        },
        _ => return false,
    };
    tx.scroll_to_y(key, to.clamp(0.0, max));
    true
}

/// A multiline field in a dialog: `layer2` with 4 pt corners (the kit's text area, drawn on OpenCode's kit), no outline of its own.
pub fn field_box(p: &Pal, field: El) -> El {
    col().key("field-box").w_full().radius(crate::tokens::radius::SMALL).fill(p.layer2).child(field)
}
