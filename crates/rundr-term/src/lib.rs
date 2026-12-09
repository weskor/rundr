//! `rundr-term`: a terminal for rune. libghostty-vt keeps the screen; a rune effect slot shows
//! it, drawn by the crate's own wgpu pass; rune's keys, pointer, wheel and input-method events
//! go back in. No window or GPU is needed to use [`Terminal`] itself.
//!
//! # The pieces
//!
//! - [`Terminal`]: a cloneable handle (UI thread only) that owns the screen. Bytes in with
//!   [`write`](Terminal::write); bytes out ([`take_outgoing`](Terminal::take_outgoing)): replies
//!   (device attributes, kitty graphics acks, size reports) and everything its input
//!   produced (encoded keys, mouse reports, pastes, focus reports). Also: resize
//!   ([`resize`](Terminal::resize), [`resize_to_px`](Terminal::resize_to_px)), scrolling,
//!   selection ([`selection_text`](Terminal::selection_text)), title
//!   ([`take_title`](Terminal::take_title)), OSC 52 ([`take_clipboard`](Terminal::take_clipboard)),
//!   link hit-testing ([`link_at`](Terminal::link_at)), input methods ([`ime`](Terminal::ime)).
//! - [`terminal_view`]: the rune element. A focusable view holding an effect slot, with handlers
//!   for keys, pointer, wheel and secondary press. What happens goes to the app through
//!   [`Hooks`], closures that get `&mut S` (the app's state).
//! - [`TermCompositor`]: the `Compositor` that draws every terminal's slot.
//! - [`Config`] / [`Theme`]: fonts, colors, padding, opacity, option-as-alt, clipboard, blink, stem thickening
//!   ([`Smoothing`]).
//!
//! # Installing
//!
//! ```text
//! # use rune::{App, AppSpec, Cx, El};
//! # use rundr_term::Terminal;
//! # struct State { terminal: Terminal }
//! # impl State { fn focused_terminal(&self) -> &Terminal { &self.terminal } }
//! # fn init() -> State { State { terminal: Terminal::new(Default::default()) } }
//! # fn view(_: &State, _: &mut Cx<State>) -> El { rune::col() }
//! // `run` opens a window.
//! App::new(AppSpec::new("demo", (800.0, 600.0), init, view))
//!     .compositor(rundr_term::TermCompositor::new())   // draws the slots; no state shared with the views
//!     .on_ime(|s, ev, _tx| s.focused_terminal().ime(ev)) // App::on_ime is a fn pointer: route it
//!     .run();
//! ```
//!
//! The elements and the compositor find each other through the effect mark
//! ([`Terminal::mark`], at least [`MARK_BASE`]); keep an app's own marks below that. An app with
//! effect slots of its own chains: `TermCompositor::render_chained(frame, &mut |pass, site| ..)`
//! hears every slot that isn't a terminal's.
//!
//! # Using it
//!
//! ```text
//! use rundr_term::{Config, Hooks, Terminal, terminal_view};
//! use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime};
//!
//! #[derive(Default)]
//! struct App { term: Option<Terminal>, sent: Vec<u8> }
//!
//! fn view(s: &App, cx: &mut Cx<App>) -> El {
//!     let hooks = Hooks::<App>::new()
//!         // Keys, mouse reports, pastes and replies: to the program (a pty, a core channel).
//!         .on_input(|s, bytes| s.sent.extend_from_slice(bytes))
//!         // Layout changed the grid: tell the program (SIGWINCH, a core resize).
//!         .on_resize(|_, cols, rows| println!("{cols}x{rows}"))
//!         // App chords win over the terminal: return true to swallow a key.
//!         .intercept(|_, ev, _| matches!(ev.key, Key::Command('t')));
//!     terminal_view(s.term.as_ref().unwrap(), cx.env().scale, hooks).grow(1.0)
//! }
//!
//! let term = Terminal::new(Config::default());
//! let mut rt = Runtime::new(App { term: Some(term.clone()), ..Default::default() }, view, (640.0, 400.0), Env::new(true, 2.0));
//! rt.frame(0.0);
//! rt.frame(1.0 / 60.0);                       // the layout handler sizes the grid
//! term.write(b"hello \x1b[1;31mworld\x1b[0m");  // the program's output
//! assert_eq!(term.screen_text()[0], "hello world");
//! let (x, y) = rt.find(&term.key()).unwrap();   // a click focuses the view, then typing reaches it
//! rt.pointer_down(x, y);
//! rt.pointer_up(x, y);
//! rt.key(KeyEvent { key: Key::Text("l".into()), mods: Mods::default() });
//! rt.frame(1.0 / 60.0);
//! assert_eq!(rt.state.sent, b"l");
//! ```
//!
//! Focus: the element marks the terminal focused on a press or key and unfocused when focus moves
//! away or the window deactivates (`Hooks::on_focus` says so). Rune tells elements nothing when focus
//! *arrives* by other means, so an app that moves focus itself (`tx.focus(term.key(), ..)`) or gets
//! `App::on_focus(true)` calls [`Terminal::set_focused`]. The cursor is solid while focused and an
//! outline otherwise; a program that asked for focus reports gets them.
//!
//! Resizing: the layout handler turns the view's size in points into a grid at the view's scale
//! (`scale` is `cx.env().scale`, passed to [`terminal_view`]). Cells are whole device pixels
//! (the font's advance rounded, the height `line_height` times ascent + descent), so columns
//! stay on the pixel grid at any scale. [`Terminal::resize`] sets a grid directly when a core
//! sizes the terminal.
//!
//! Keys: rune's `KeyEvent` plus `Tx::physical_key` and `Tx::key_base` become one libghostty-vt key
//! event, encoded in the mode the program asked for (legacy, kitty keyboard, application cursor,
//! win32-input-mode). Scripts and platforms without a physical key fall back to the key the typed
//! character is on. Copy and paste are Cmd-C and Cmd-V on macOS, Ctrl-Shift-C and Ctrl-Shift-V
//! elsewhere, after `Hooks::intercept` has had the key. Other Cmd chords on macOS aren't the
//! program's: the element returns false and rune offers them to the app.
//!
//! Mouse: a program that tracks the mouse gets presses, motion and wheel (Shift keeps the mouse for
//! selecting); otherwise a drag selects with libghostty's own gesture logic (double click: word,
//! triple click: line; copy on release), the wheel scrolls the history, or sends arrow keys on the
//! alternate screen. Right-click is the app's menu (`Hooks::on_context_menu`) unless
//! [`Terminal::set_right_click_to_program`]. The link modifier (Cmd on macOS, Ctrl elsewhere) underlines
//! the link under the pointer and `Hooks::on_link` hears the click.
//!
//! # Drawing
//!
//! The compositor draws each terminal in its slot with one instanced-quad pipeline per target
//! format: cell backgrounds merged into runs, glyphs from a shelf-packed atlas (a coverage mask
//! and an RGBA page for emoji, filled as glyphs first appear), underline and strikethrough as rects,
//! box-drawing and block characters as exact device-pixel rectangles (`sprites`), powerline separators
//! and the record dot as cell-sized coverage masks, kitty graphics as textured quads, the
//! cursor in four shapes, and an input method's preedit under it. Slot clipping and fades use
//! rune's `CLIP_WGSL`; colors follow `srgb_blend` (rune's default sRGB blending, or linear). Rows
//! libghostty didn't change reuse their quads from the last frame.
//!
//! Fonts come from the system (fontique) and are rasterized with swash, unhinted, at
//! `font_size * scale` pixels, their stems thickened the way macOS font smoothing does and rune does to its own text on macOS (`smooth`: each
//! outline is dilated by a radius that grows with the ink's brightness and the size, `min(ppem (0.0058 + 0.01 q), 0.3) * 0.93` with
//! `q` the ink's linear luminance in quarters, so light text on a dark ground is firmer than dark on light; `Config::smoothing`
//! switches it, `Auto` doing what rune does here). A glyph has one mask per distinct radius (at most five at a size, usually two or three), emoji,
//! box drawing and the other sprites are never thickened, and cell metrics and glyph positions don't depend on it. The families: the configured families, then `Config::extra_fonts`, then the
//! platform's monospace fonts, then symbol, CJK and color emoji fallbacks. Bold and italic use
//! the family's own faces, variable axes or synthesis. An emoji sequence the font makes one glyph
//! of with OpenType substitution (flags, families, skin tones in Noto Color Emoji) draws as that glyph.
//!
//! # Measured
//!
//! A full 200x60 screen of text with a new character, foreground and background in every cell, every
//! frame, offscreen on an Apple-silicon Mac (`cargo run --release -p rundr-term --example bench`:
//! rune's frame, the compositor, submit and wait for the GPU; 100 frames after warm-up):
//!
//! | scale | pixels | 256 colors | one color |
//! | --- | --- | --- | --- |
//! | 1x | 1600x1140 | 2.2 ms mean (p95 2.5) | 1.5 ms |
//! | 2x | 3400x2280 | 3.0 ms mean (p95 3.1) | 2.0 ms |
//!
//! Of that, reading the whole screen from libghostty and building the quads is 1.2 ms of CPU; the
//! rest is the upload of ~480 KB of quads and the GPU. A frame where one row changed rebuilds one
//! row. First use of a font costs: loading the system font list takes ~0.15 s of CPU on the first
//! `Terminal::new` of a process.
//!
//! # Known gaps
//!
//! - Key releases aren't reported (kitty keyboard's release events): rune's `on_key` is press-only.
//! - Right-clicks reach a program only as a press and release together (rune has no secondary
//!   press-down), and only when [`Terminal::set_right_click_to_program`] is on.
//! - Nerd Font icons draw only if an installed or `extra_fonts` font has them, at the glyph's own size
//!   (herdr-app fits them to the cell from a bundled symbols font); powerline separators are exact.
//! - Ligatures are off (cells are one glyph each); combining marks draw over their base, but there is no
//!   general shaping: complex scripts and sequences a font can't make one glyph of are not joined.
//! - Apple Color Emoji joins its sequences with AAT tables, which swash doesn't run: flags show as
//!   two letter tiles and a family as separate people on macOS.
//! - Wide glyphs from fallback fonts are centered in their two cells, not scaled.
//! - The pointer shape doesn't change over a link (rune sets cursors per view build).
//! - Cursor blink asks for continuous frames while a terminal is focused; it is off by default.
//! - The system's bell, and OSC 9 / 777 notifications, are not surfaced (libghostty-vt reports no event).

#![allow(clippy::type_complexity, clippy::too_many_arguments)]

mod atlas;
pub mod config;
mod draw;
mod element;
mod font;
mod input;
pub mod links;
pub mod paths;
pub mod pasted;
mod render;
mod smooth;
mod snapshot;
pub mod sprites;
mod terminal;
pub mod vt;
pub mod win32_keys;

pub use config::{Config, Rgb, Smoothing, Theme};
pub use element::{Hooks, link_modifier, terminal_view};
pub use render::TermCompositor;
pub use snapshot::{Line, Snapshot, snapshot_of};
pub use vt::Select;
pub use terminal::{Button, FindStatus, LinkTarget, MARK_BASE, MouseAction, PathLink, Places, Point, PromptJump, Terminal};
