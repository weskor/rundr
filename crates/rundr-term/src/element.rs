//! The rune element a terminal is shown by: a focusable effect slot (the compositor draws
//! the grid into it) with handlers that feed rune's keys, pointer, wheel and input-method
//! events to the [`Terminal`] and pass what it produces on to the app's hooks.

use crate::terminal::{Button, LinkTarget, MouseAction, PathLink, Terminal};
use crate::vt::Select;
use rune::{Cursor, Drag, El, Key, KeyEvent, Mods, Phase, PhysicalInput, PointerButton, PointerEvent, Tx, effect, el};
use std::rc::Rc;

/// What the app wants to hear from a terminal view. Every hook gets the app's state, so a
/// pane can wire itself to its core channel. All are optional; bytes and resizes the
/// terminal produces with no hook to take them stay queued for
/// [`Terminal::take_outgoing`] and [`Terminal::take_resize`].
pub struct Hooks<S> {
    on_input: Option<Hook<S, [u8]>>,
    on_resize: Option<Hook<S, (u16, u16)>>,
    on_press: Option<Rc<dyn Fn(&mut S, &mut Tx)>>,
    on_focus: Option<Hook<S, bool>>,
    on_context_menu: Option<Rc<dyn Fn(&mut S, [f32; 2], Option<LinkTarget>, &mut Tx)>>,
    on_link: Option<Rc<dyn Fn(&mut S, LinkTarget, Option<&str>)>>,
    on_path: Option<Rc<dyn Fn(&mut S, PathLink, bool, &mut Tx)>>,
    on_paste: Option<Rc<dyn Fn(&mut S, &str, &mut Tx)>>,
    intercept: Option<Rc<dyn Fn(&mut S, &KeyEvent, &mut Tx) -> bool>>,
}

/// A hook that takes the app's state and one event (a tuple's parts for two).
type Hook<S, E> = Rc<dyn Fn(&mut S, &E)>;

impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        Hooks {
            on_input: self.on_input.clone(),
            on_resize: self.on_resize.clone(),
            on_press: self.on_press.clone(),
            on_focus: self.on_focus.clone(),
            on_context_menu: self.on_context_menu.clone(),
            on_link: self.on_link.clone(),
            on_path: self.on_path.clone(),
            on_paste: self.on_paste.clone(),
            intercept: self.intercept.clone(),
        }
    }
}

impl<S> Default for Hooks<S> {
    fn default() -> Self {
        Hooks { on_input: None, on_resize: None, on_press: None, on_focus: None, on_context_menu: None, on_link: None, on_path: None, on_paste: None, intercept: None }
    }
}

impl<S: 'static> Hooks<S> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bytes for the program: encoded keys, mouse reports, pastes, replies, focus reports.
    pub fn on_input(mut self, f: impl Fn(&mut S, &[u8]) + 'static) -> Self {
        self.on_input = Some(Rc::new(move |s, bytes| f(s, bytes)));
        self
    }

    /// The layout changed the grid to `cols` x `rows`.
    pub fn on_resize(mut self, f: impl Fn(&mut S, u16, u16) + 'static) -> Self {
        self.on_resize = Some(Rc::new(move |s, &(cols, rows)| f(s, cols, rows)));
        self
    }

    /// The pointer went down in the view: focus its pane.
    pub fn on_press(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }

    /// The terminal took or lost the keyboard (a press or key took it; focus moving away or
    /// the window deactivating lost it).
    pub fn on_focus(mut self, f: impl Fn(&mut S, bool) + 'static) -> Self {
        self.on_focus = Some(Rc::new(move |s, &focused| f(s, focused)));
        self
    }

    /// A right-click the program doesn't take, at a window point: the pane's menu.
    pub fn on_context_menu(mut self, f: impl Fn(&mut S, [f32; 2], Option<LinkTarget>, &mut Tx) + 'static) -> Self {
        self.on_context_menu = Some(Rc::new(f));
        self
    }

    /// The link modifier (Cmd on macOS, Ctrl elsewhere) was held over a link when it was clicked: the link, and
    /// for one the program marked (OSC 8) the text it shows. Opening it is the app's (`links::open` for an
    /// external one); the terminal never opens anything itself.
    pub fn on_link(mut self, f: impl Fn(&mut S, LinkTarget, Option<&str>) + 'static) -> Self {
        self.on_link = Some(Rc::new(f));
        self
    }

    /// The link modifier was held over a path that names a file or folder when it was clicked: the path, and whether Shift was held too (the secondary way to open it).
    /// Opening it is the app's; the terminal never opens anything itself.
    pub fn on_path(mut self, f: impl Fn(&mut S, PathLink, bool, &mut Tx) + 'static) -> Self {
        self.on_path = Some(Rc::new(f));
        self
    }

    /// The person's paste (the paste chord, a middle click): the clipboard's text goes to the app instead
    /// of the program, which decides whether and how to type it ([`Terminal::paste`]). Without this hook
    /// the terminal pastes it at once.
    pub fn on_paste(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_paste = Some(Rc::new(f));
        self
    }

    /// Runs on every key before the terminal sees it; true swallows it (app chords). The terminal
    /// handles copy and paste itself afterwards.
    pub fn intercept(mut self, f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static) -> Self {
        self.intercept = Some(Rc::new(f));
        self
    }

    /// The person's paste of `text`: the app's hook decides, else the terminal types it.
    fn paste(&self, term: &Terminal, s: &mut S, text: &str, tx: &mut Tx) {
        match &self.on_paste {
            Some(f) => f(s, text, tx),
            None => {
                term.paste(text);
                self.flush(term, s);
            }
        }
    }

    /// Hands the app what `term` queued: bytes, a new size, a focus change.
    fn flush(&self, term: &Terminal, s: &mut S) {
        if let Some(f) = &self.on_input {
            let bytes = term.take_outgoing();
            if !bytes.is_empty() {
                f(s, &bytes[..]);
            }
        }
        if let Some(f) = &self.on_resize
            && let Some((cols, rows)) = term.take_resize()
        {
            f(s, &(cols, rows));
        }
        if let Some(f) = &self.on_focus
            && let Some(focused) = term.take_focus_change()
        {
            f(s, &focused);
        }
    }
}

/// The link modifier: Cmd on macOS, Ctrl elsewhere. Shift may be held with it: a path then opens in the editor ([`Hooks::on_path`]), the other links as without it.
pub fn link_modifier(m: Mods) -> bool {
    m.cmd && !m.alt && if cfg!(target_os = "macos") { !m.ctrl } else { !m.logo }
}

fn is_chord(ev: &KeyEvent, letter: char) -> bool {
    let m = ev.mods;
    if !matches!(ev.key, Key::Command(c) if c == letter) {
        return false;
    }
    // Cmd-C on a Mac; Ctrl-Shift-C elsewhere (Ctrl-C is the program's).
    if cfg!(target_os = "macos") { m.logo && !m.shift && !m.alt && !m.ctrl } else { m.ctrl && m.shift && !m.alt && !m.logo }
}

/// A handler of the terminal's that changed nothing the view reads, so the window need not be built again: but when it moved what the input-method anchor is built from (a wheel that scrolls the
/// cursor out of view or back, a key that brings the view back to it), the view is stale until something else commits, so this one does. A wheel moves the anchor for as many notches as the cursor
/// takes to leave the view, and a key almost never: the hot paths stay live-only.
fn live_unless_anchor_moved(t: &Terminal, before: Option<[f32; 4]>, tx: &mut Tx) {
    if t.ime_anchor() == before {
        tx.live_only();
    }
}

/// A terminal as a view: fills its parent (size it with the usual `El` methods, `grow` in a
/// row or column), is focusable, and holds the effect slot [`TermCompositor`](crate::TermCompositor)
/// draws into. `scale` is `cx.env().scale`.
pub fn terminal_view<S: 'static>(term: &Terminal, scale: f32, hooks: Hooks<S>) -> El {
    let hooks = Rc::new(hooks);
    term.set_view_scale(scale);
    let mut root = effect(term.mark()).key(term.key()).focusable(true).w_full().h_full().min_w(0.0).min_h(0.0).cursor(Cursor::Text).pointer_buttons([PointerButton::Middle]);

    {
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_layout_tx(move |s: &mut S, [_, _, w, hh], _tx| {
            t.resize_to_px((w * scale).round().max(1.0) as u32, (hh * scale).round().max(1.0) as u32, scale);
            h.flush(&t, s);
        });
    }
    {
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if let Some(f) = &h.intercept
                && f(s, ev, tx)
            {
                return true;
            }
            if is_chord(ev, 'c') {
                if let Some(text) = t.selection_text() {
                    tx.copy(text);
                }
                return true;
            }
            if is_chord(ev, 'v') {
                let (t, h) = (t.clone(), h.clone());
                tx.read_clipboard(move |s: &mut S, content, tx| {
                    if !content.text().is_empty() {
                        h.paste(&t, s, content.text(), tx);
                    }
                });
                return true;
            }
            // Command chords are the app's; the program never sees them.
            if cfg!(target_os = "macos") && ev.mods.logo {
                return false;
            }
            let anchor = t.ime_anchor();
            t.set_focused(true);
            let handled = t.key_down(ev, tx.physical_key(), tx.key_base());
            h.flush(&t, s);
            if handled {
                live_unless_anchor_moved(&t, anchor, tx);
            }
            handled
        });
    }
    {
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
            let at = (d.x, d.y);
            let anchor = t.ime_anchor();
            let mods = tx.mods();
            match tx.button() {
                PointerButton::Middle => match d.phase {
                    Phase::Down => {
                        if !t.mouse(MouseAction::Press, Some(Button::Middle), at, mods) {
                            let (t, h) = (t.clone(), h.clone());
                            tx.read_clipboard(move |s: &mut S, content, tx| {
                                if !content.text().is_empty() {
                                    h.paste(&t, s, content.text(), tx);
                                }
                            });
                        }
                    }
                    Phase::Up => {
                        t.mouse(MouseAction::Release, Some(Button::Middle), at, mods);
                    }
                    Phase::Move => {}
                },
                _ => match d.phase {
                    Phase::Down => {
                        t.set_focused(true);
                        if let Some(f) = &h.on_press {
                            f(s, tx);
                        }
                        if link_modifier(mods)
                            && let Some((target, shown)) = t.link_with_text_at(at)
                        {
                            match target {
                                LinkTarget::Path(path) => {
                                    if let Some(f) = &h.on_path {
                                        f(s, path, mods.shift, tx);
                                    }
                                }
                                other => {
                                    if let Some(f) = &h.on_link {
                                        f(s, other, shown.as_deref());
                                    }
                                }
                            }
                            t.set_link_click(true);
                        } else if !t.mouse(MouseAction::Press, Some(Button::Left), at, mods) {
                            t.select(Select::Press, at);
                        }
                    }
                    Phase::Move => {
                        if t.selecting() {
                            t.select(Select::Drag, at);
                        } else if t.buttons_down() > 0 {
                            t.mouse(MouseAction::Motion, Some(Button::Left), at, mods);
                        }
                    }
                    Phase::Up => {
                        if !t.set_link_click(false) {
                            if t.selecting() {
                                t.select(Select::Release, at);
                                // Copy on select, as in herdr.
                                if let Some(text) = t.selection_text() {
                                    tx.copy(text);
                                }
                            }
                            t.mouse(MouseAction::Release, Some(Button::Left), at, mods);
                        }
                    }
                },
            }
            h.flush(&t, s);
            // A press that gives the terminal the keyboard brings the anchor with it, and a selection dragged past an edge may scroll the cursor out of view or back: both commit.
            if t.take_focus_change().is_none() {
                live_unless_anchor_moved(&t, anchor, tx);
            }
        });
    }
    {
        // Right-click is the app's menu, even when the program tracks the mouse (agent TUIs do,
        // and then a pane had no menu at all), unless the pane sends right-clicks to its program.
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_secondary_press_local(move |s: &mut S, p: PointerEvent, tx: &mut Tx| {
            let (mods, at) = (tx.mods(), (p.x, p.y));
            if t.right_click_to_program() && t.takes_mouse(mods) {
                t.mouse(MouseAction::Press, Some(Button::Right), at, mods);
                t.mouse(MouseAction::Release, Some(Button::Right), at, mods);
            } else if let Some(f) = &h.on_context_menu {
                // The link under the press, whether or not the link modifier is held: what a menu of a link has rows for.
                let link = t.link_with_text_at(at).map(|(target, _)| target);
                f(s, [p.window_x, p.window_y], link, tx);
            }
            h.flush(&t, s);
        });
    }
    {
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_pointer_move_local(move |s: &mut S, p: PointerEvent, tx: &mut Tx| {
            let mods = tx.mods();
            let at = (p.x, p.y);
            let anchor = t.ime_anchor();
            t.hover(Some(at), link_modifier(mods));
            if t.buttons_down() == 0 && !t.selecting() {
                // To a program that tracks the mouse this is bytes, and sending bytes brings a view scrolled back down to the cursor.
                t.mouse(MouseAction::Motion, None, at, mods);
            }
            h.flush(&t, s);
            live_unless_anchor_moved(&t, anchor, tx);
        });
    }
    {
        let t = term.clone();
        root = root.on_hover_change(move |_: &mut S, inside, tx: &mut Tx| {
            if !inside {
                t.hover(None, false);
            }
            tx.live_only();
        });
    }
    {
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_wheel(move |s: &mut S, e, tx: &mut Tx| {
            let anchor = t.ime_anchor();
            t.wheel(&e, (e.x, e.y));
            h.flush(&t, s);
            live_unless_anchor_moved(&t, anchor, tx);
            true
        });
    }
    {
        let (t, h) = (term.clone(), hooks.clone());
        root = root.on_physical_input(move |s: &mut S, ev: &PhysicalInput, tx: &mut Tx| {
            match ev {
                PhysicalInput::FocusLost => {
                    t.set_focused(false);
                    h.flush(&t, s);
                }
                // The link modifier pressed or let go with the pointer still: the underline follows.
                PhysicalInput::Modifiers(m) if t.is_hovered() && t.refresh_link(link_modifier(*m)) => tx.live_only(),
                _ => {}
            }
            false
        });
    }
    // Where an input method puts its candidate window: the cursor's cell, while focused.
    if let Some([x, y, w, h]) = term.ime_anchor() {
        root = root.child(el().absolute(x, y).size(w, h).ime_cursor());
    }
    root
}
