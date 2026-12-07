//! What `opencode-ui`'s own menu engine and toast stack need of their host, so every menu, submenu and toast of the window is OpenCode's component and
//! not the platform's or the kit's: [`OcHost`] holds their state, `Rundr` implements [`PopupHost`] and [`ToastHost`] over it.
//!
//! - **Menus** are `opencode_ui::popup` menus drawn in the window on every platform (`open_drawn`; the right-click menus of the terminal, spaces, agents and
//!   tabs included, [`Rundr::context_menu`]). They close when a row is picked or the pointer goes outside; Escape and Tab close them; and a key they do not
//!   use (`j`, `space`) closes them and is the view's, or the window's own chord ([`Rundr::menu_key`]). Focus goes back where it was when they closed
//!   (the popup's own machine for a menu at a trigger or a point; the view's keys for the Changes view's triggers, which do not take the keyboard).
//! - **Toasts** are `opencode_ui::toast`'s stack (320 wide, bottom right, `layer1`, 8 pt corners): what `Rundr::toast` queues is shown there
//!   ([`Rundr::pump_toasts`]), a failure with "Copy details", the timers held while the pointer is over the stack and while the window is hidden
//!   ([`Rundr::toasts_visibility`]).

use crate::state::Rundr;
use opencode_ui::popup::{self, Menu, Popup, PopupHost};
use opencode_ui::toast::{self, ActionMeta, Entry, StatusToast, ToastAction, ToastButton, ToastHost};
use rune::{El, Key, KeyEvent, Tx};
use rune_knobs::Knobs;
use rune_theme_opencode::icons as ic;
use serde_json::json;

pub use rundr_core::overlays::SINK;

/// What a toast's button does: the buttons the toasts of the app have (`ToastView`'s `show`, `open` and `agent`), and a failure's "Copy details".
#[derive(Clone, Debug, PartialEq)]
pub enum ToastAct {
    /// "Show terminal": select the terminal at this address.
    Show(String),
    /// "Open request": open this `https://` address.
    Open(String),
    /// "Show changes": the Review source read since the send of this record (of this space).
    Changes { space: String, id: String },
    /// "Show agent": select this agent's terminal.
    Agent(String),
    /// "Answer": open the question a script of an automation asks (`rundr_feature_automations_ui::ask`).
    Answer,
    /// "Undo": put the close with this id back (`closed`).
    Undo(u64),
    /// "Copy details": put this text (the toast's words) on the clipboard.
    Copy(String),
    /// A tip card's button (`rundr_feature_tips`): run this action (a command, `files.open`) and close the card.
    TipDo { label: String, action: String },
    /// A tip card's "Don't show tips": the setting goes off.
    TipOff,
}

/// The state `opencode-ui`'s engines keep for the window.
#[derive(Default)]
pub struct OcHost {
    pub popup: Popup<Rundr>,
    pub knobs: Knobs,
    pub toast: StatusToast<ToastAct>,
    /// The frame clock of the last poll or key, in seconds (what the submenu's aiming and the toasts' timers read).
    pub clock: f64,
    /// Which mode the windows draw their text in (`rundr_settings::rendering`).
    pub rendering: rundr_settings::rendering::State,
}

impl PopupHost for Rundr {
    fn popup(&self) -> &Popup<Self> {
        &self.oc.popup
    }

    fn popup_mut(&mut self) -> &mut Popup<Self> {
        &mut self.oc.popup
    }

    fn knobs(&self) -> &Knobs {
        &self.oc.knobs
    }

    fn clock(&self) -> f64 {
        self.oc.clock
    }

    /// A dialog of the view is under the menu where one is open (a menu opened from a dialog's own button).
    fn over_modal(&self) -> bool {
        !self.overlays.is_empty() || self.change_front().and_then(|id| self.changes.get(id)).is_some_and(|v| v.writing.panel != rundr_change::layers::Panel::None)
    }
}

impl ToastHost for Rundr {
    type CustomAction = ToastAct;

    fn toast(&self) -> &StatusToast<ToastAct> {
        &self.oc.toast
    }

    fn toast_mut(&mut self) -> &mut StatusToast<ToastAct> {
        &mut self.oc.toast
    }

    fn clock(&self) -> f64 {
        self.oc.clock
    }

    fn reduced_motion(&self) -> bool {
        rundr_ui::motion::reduced()
    }

    fn custom_action_meta(&self, action: &ToastAct) -> ActionMeta {
        match action {
            ToastAct::Show(address) => ActionMeta { key: "toast-show", label: "Show terminal".to_owned(), dedup: address.clone() },
            ToastAct::Changes { id, .. } => ActionMeta { key: "toast-changes", label: "Show changes".to_owned(), dedup: id.clone() },
            ToastAct::Open(address) => ActionMeta { key: "toast-open", label: "Open request".to_owned(), dedup: address.clone() },
            ToastAct::Agent(address) => ActionMeta { key: "toast-agent", label: "Show agent".to_owned(), dedup: address.clone() },
            ToastAct::Answer => ActionMeta { key: "toast-answer", label: "Answer".to_owned(), dedup: String::new() },
            ToastAct::Undo(id) => ActionMeta { key: "toast-undo", label: "Undo".to_owned(), dedup: id.to_string() },
            ToastAct::Copy(text) => ActionMeta { key: "toast-copy-details", label: "Copy details".to_owned(), dedup: text.clone() },
            ToastAct::TipDo { label, action } => ActionMeta { key: "toast-tip-do", label: label.clone(), dedup: action.clone() },
            ToastAct::TipOff => ActionMeta { key: "toast-tip-off", label: "Don't show tips".to_owned(), dedup: String::new() },
        }
    }

    /// A tip stays until its cross or one of its buttons (the tips' card has no Escape).
    fn custom_action_blocks_escape(&self, action: &ToastAct) -> bool {
        matches!(action, ToastAct::TipDo { .. } | ToastAct::TipOff)
    }

    /// Any card that left the stack: the tips' machine hears of its own.
    fn on_closed(&mut self, id: u64) {
        rundr_feature_tips::closed(self, id);
    }

    fn on_dismissed(&mut self, _id: u64, tx: &mut Tx) {
        self.keyboard_back(tx);
    }

    fn on_custom_action(&mut self, id: u64, action: ToastAct, tx: &mut Tx) {
        toast::dismiss_id(self, id);
        self.keyboard_back(tx);
        match action {
            ToastAct::Show(address) | ToastAct::Agent(address) => self.run("agent.focus", json!({ "terminal": address }), tx),
            ToastAct::Changes { space, id } => self.record_show_changes(&space, &id, tx),
            ToastAct::Open(address) => crate::hosts::overview::open_url(&address),
            ToastAct::Answer => self.ask_answer(),
            ToastAct::Undo(id) => self.closed_undo(Some(id), tx),
            ToastAct::Copy(text) => tx.copy_rich(rune::ClipboardContent::new(text)),
            ToastAct::TipDo { action, .. } => self.run_action(&action, tx),
            ToastAct::TipOff => rundr_feature_tips::off(self),
        }
    }
}

impl Rundr {
    /// Moves what `Rundr::toast` queued into OpenCode's stack, at the window's clock (`oc.clock`). A failure carries a "Copy details" button beside its
    /// own, if it has one.
    pub(crate) fn show_queued_toasts(&mut self) {
        for view in self.toasts.take_queue() {
            let mut entry = Entry::new(view.title.clone(), (!view.body.is_empty()).then(|| view.body.clone()), false);
            let own = view.show.map(ToastAct::Show).or(view.open.map(ToastAct::Open)).or(view.agent.map(ToastAct::Agent)).or(view.changes.map(|(space, id)| ToastAct::Changes { space, id }));
            entry.lead = view.lead.map(|state| opencode_ui::toast::Lead(rundr_ui::agent_mark::agent_mark(rundr_ui::theme::kit(self.dark()), "toast-mark", state, rundr_ui::agent_mark::MarkSize::Glyph)));
            if view.error {
                entry.icon = Some(&ic::CIRCLE_EXCLAMATION);
                let details = if view.body.is_empty() { view.title.clone() } else { format!("{}\n{}", view.title, view.body) };
                // Both buttons in a row (the stack's single `action` has room for one).
                entry.buttons = own.map(|a| ToastButton::primary(self.custom_action_meta(&a).label, a)).into_iter().chain([ToastButton::secondary("Copy details", ToastAct::Copy(details)).with_key("toast-copy-details")]).collect();
            } else {
                entry.action = own.map(ToastAction::Custom);
            }
            toast::show(self, entry, Some(crate::toasts::seconds(view.error)));
        }
    }

    /// The poll's turn for the stack and the menus: queued toasts show, timed ones close, a submenu's aim is followed; true when the view must be committed (a toast came or went, or a submenu timer changed the drawn menu).
    pub(crate) fn pump_oc_toasts(&mut self, tx: &mut Tx) -> bool {
        self.oc.clock = tx.clock();
        let before: Vec<u64> = self.oc.toast.stack.entries().iter().map(|e| e.id).collect();
        self.show_queued_toasts();
        let menu = popup::poll(self, tx);
        let now = tx.clock();
        let ran = toast::poll(self, now, tx);
        let moved = before != self.oc.toast.stack.entries().iter().map(|e| e.id).collect::<Vec<_>>();
        // A toast arriving or leaving is one of the few things that move (`rundr_ui::motion::Reason::Toast`).
        if moved {
            rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Toast);
        }
        ran || moved || menu
    }

    /// The window was hidden or minimised, or shown again: no toast's time runs while it is hidden.
    pub fn toasts_visibility(&mut self, shown: bool, tx: &mut Tx) {
        self.oc.clock = tx.clock();
        toast::visibility(self, shown, tx);
    }

    /// Opens `menu` under the element keyed `anchor`; `pick` gets the id of the row chosen, or none when the menu closed some other way. The menu is
    /// drawn in the window on every platform and closes at once on a pick.
    pub fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: impl FnOnce(&mut Rundr, Option<&str>, &mut Tx) + 'static) {
        self.oc.clock = tx.clock();
        // A handler cannot read where its trigger stands (`rune::memo` answers only while a view builds): the menu opens as tall as the window lets it, and Rune reads the trigger's box (in layout
        // points) after this handler and before the commit, when the menu is fitted to the room under it. A scene that opens its menu while it builds has no such read, and keeps the first fit.
        let key = anchor.to_owned();
        let menu = fitted(menu, 0.0, self.narrow.height());
        tx.read_layout(anchor.to_owned(), move |s: &mut Rundr, at: Option<[f32; 4]>, _: &mut Tx| {
            if let Some(at) = at.filter(|_| s.menu_open_at(&key)) {
                popup::fit_rows(s, rows_under(at[1] + at[3], s.narrow.height()));
            }
        });
        // Tagged with its trigger: the trigger stays pressed while the menu is open (`menu_open_at`, `rundr_ui::menu::trigger`). `was`: where the keyboard was, with its ring; none when the trigger has it (opened with a key).
        let (was, by_key) = (tx.focused().filter(|k| *k != anchor).map(|k| (k.to_owned(), tx.focus_visible())), tx.focused() == Some(anchor));
        popup::open_drawn(self, menu.tag(anchor), anchor.to_owned(), tx, move |s: &mut Rundr, id: Option<&str>, tx: &mut Tx| {
            s.keyboard_after_menu(was, by_key, tx);
            pick(s, id, tx);
            // What the pick opened gives the keyboard back to the window's root when it closes (`overlay::machine`).
            s.overlays_opened_from(crate::overlay::machine::Back::Root);
        });
        // The menu grows out of its trigger (`motion::Reason::Popover`): a command that opened it landed at once, this commit does not.
        rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Popover);
    }

    /// Opens `menu` at a right-click, drawn in the window on every platform. `pick` gets the id of the row chosen, or none when the menu closed some other
    /// way; focus is back where it was before (the popup's machine for a menu at a point). The press is in window points; the window's zoom scales what is drawn.
    pub fn context_menu(&mut self, menu: Menu, at: [f32; 2], tx: &mut Tx, pick: impl FnOnce(&mut Rundr, Option<&str>, &mut Tx) + 'static) {
        self.oc.clock = tx.clock();
        let zoom = self.settings.zoom.max(0.1);
        let menu = fitted(menu, at[1] / zoom, self.narrow.height());
        // Where the keyboard was when the menu opened, with the ring it had: it goes back there as the menu closes, and an overlay the pick opens gives it back there too.
        let (back, was) = (tx.focused().map(|k| (k.to_owned(), tx.focus_visible())), crate::overlay::machine::opener_of(tx.focused().map(str::to_owned)));
        popup::open_drawn(self, menu, (at[0] / zoom, at[1] / zoom), tx, move |s: &mut Rundr, id: Option<&str>, tx: &mut Tx| {
            s.keyboard_after_menu(back, false, tx);
            pick(s, id, tx);
            s.overlays_opened_from(was);
        });
        rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Popover);
    }

    /// A menu has closed, however: the keyboard goes to `was`, the element that had it when the menu opened, with the ring it had (a control a key had reached keeps its ring). With none, in the Changes view to the view's place (Space, the leader of the view's keys,
    /// would press a trigger that kept it); elsewhere a menu opened with a key on its trigger (`by_key`) is left to the popup, which hands the keyboard back to that trigger, and one opened with nothing focused gives it to the terminal (never nowhere).
    fn keyboard_after_menu(&mut self, was: Option<(String, bool)>, by_key: bool, tx: &mut Tx) {
        match was { Some((key, ring)) => tx.focus(key, ring), None if self.change_front().is_some() => tx.focus(SINK, false), None if by_key => {}, None => self.focus_element_ringed(tx, false) }
    }

    /// Whether the menu that opens from the element keyed `anchor` is showing: its trigger is drawn pressed (`rundr_ui::menu::trigger`).
    pub fn menu_open_at(&self, anchor: &str) -> bool {
        self.oc.popup.tag_str() == Some(anchor)
    }

    /// Whether a menu of the view is open: the view has no keys then.
    pub fn change_menu_open(&self) -> bool {
        self.oc.popup.is_open()
    }

    /// A key while a menu of `opencode-ui` is open. The menu keeps the keys that move its highlight, open and close it and pick (`Up` `Down` `Left` `Right`
    /// `Home` `End` `PageUp` `PageDown` `Enter`, `Escape` and `Tab`); any other key closes it and is the view's (the Changes view: `j` moves the cursor and
    /// `space w` hides whitespace changes as the item's own key says; a `Space` therefore does not pick: `Enter` does) or the window's own chord, and the
    /// terminal that had the keyboard has it again. Whether the key was taken.
    pub fn menu_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        // A searchable menu (the theme picker) has the keyboard in its field, whose own keys the menu answers (`on_input_key`): the typing is the field's.
        if !self.oc.popup.is_open() || !self.oc.popup.holds_focus() {
            return false;
        }
        self.oc.clock = tx.clock();
        let menus = matches!(ev.key, Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Enter | Key::Escape | Key::Tab);
        if menus {
            return popup::key(self, ev, tx);
        }
        popup::dismiss(self, tx);
        if self.change_front().is_some() {
            tx.blur();
            self.change_key(ev, tx);
            return true;
        }
        self.focus_element(tx);
        false
    }

    /// The window's floating layer: the menu's surface and the scrim under it that closes it, the toast stack, and the element focus rests on.
    pub fn menu_floating(&self, p: &opencode_ui::palette::Pal, layer: &mut Vec<El>) {
        layer.push(rune::el().key(SINK).absolute(0.0, 0.0).size(1.0, 1.0).focusable(true).tab_index(-1).no_focus_ring().a11y_hidden());
        layer.extend(toast::view(self, p));
        layer.extend(popup::view(self, p));
    }
}

/// What a toast on screen shows, for the tests: the words and the one button's target.
#[cfg(test)]
impl Rundr {
    /// The titles of the toasts on screen, oldest first, from the stack the window draws.
    pub fn toast_titles(&self) -> Vec<String> {
        self.shown_toasts().into_iter().map(|t| t.title).collect()
    }

    /// The toasts on screen, oldest first, as `Rundr::toast` queued them.
    pub fn shown_toasts(&self) -> Vec<crate::toasts::ToastView> {
        self.oc
            .toast
            .stack
            .entries()
            .iter()
            .filter_map(|e| match &e.options {
                toast::Shown::Status(entry) => {
                    let target = |want: fn(&ToastAct) -> Option<&String>| entry.buttons.iter().map(|b| &b.action).chain(match &entry.action { Some(ToastAction::Custom(a)) => Some(a), _ => None }).find_map(|a| want(a).cloned());
                    Some(crate::toasts::ToastView {
                        title: entry.title.clone(),
                        body: entry.description.clone().unwrap_or_default(),
                        error: entry.icon.is_some_and(|i| i.name == ic::CIRCLE_EXCLAMATION.name),
                        agent: target(|a| if let ToastAct::Agent(x) = a { Some(x) } else { None }),
                        show: target(|a| if let ToastAct::Show(x) = a { Some(x) } else { None }),
                        open: target(|a| if let ToastAct::Open(x) = a { Some(x) } else { None }),
                        changes: target(|a| if let ToastAct::Changes { id, .. } = a { Some(id) } else { None }).map(|id| (String::new(), id)),
                        lead: None,
                    })
                }
                toast::Shown::Uploads => None,
            })
            .collect()
    }
}

/// The rows a menu may show before they scroll, from `top` (a trigger's lower edge, or a press) to 16 pt above the bottom of a window `window` high, both in layout points (what the zoom leaves of the
/// window's): never fewer than the 11.5 it has by default.
fn rows_under(top: f32, window: f32) -> f32 {
    let look = opencode_ui::popover::MENU;
    // Before the first frame (a scene opens its menu while it builds) nothing was measured: the scenes' own 800.
    let window = if window > 0.0 { window } else { 800.0 };
    ((window - top - 16.0 - 2.0 * look.inset) / look.row_h).floor().max(11.5)
}

/// `menu` that grows to the window's free height under `top` before its rows scroll (`Menu::rows_before_scroll`, [`rows_under`]).
fn fitted(menu: Menu, top: f32, window: f32) -> Menu {
    let rows = rows_under(top, window);
    if rows > 11.5 { menu.rows_before_scroll(rows) } else { menu }
}
