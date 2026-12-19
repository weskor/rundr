//! The element's handlers through rune's runtime: input events in, hooks and terminal state out.

use rundr_term::{Config, Hooks, Terminal, terminal_view};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, WheelEvent, col, el};

#[derive(Default)]
struct State {
    term: Option<Terminal>,
    sent: Vec<u8>,
    grid: Option<(u16, u16)>,
    resizes: u32,
    pressed: u32,
    menu: Option<[f32; 2]>,
    focus: Vec<bool>,
    swallowed: u32,
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let hooks = Hooks::<State>::new()
        .on_input(|s, bytes| s.sent.extend_from_slice(bytes))
        .on_resize(|s, cols, rows| {
            s.grid = Some((cols, rows));
            s.resizes += 1;
        })
        .on_press(|s, _| s.pressed += 1)
        .on_focus(|s, focused| s.focus.push(focused))
        .on_context_menu(|s, at, _, _| s.menu = Some(at))
        .intercept(|s, ev, _| {
            // The app's own chord: ctrl-t never reaches the terminal.
            let taken = matches!(&ev.key, Key::Text(t) if t == "T") && ev.mods.ctrl;
            s.swallowed += taken as u32;
            taken
        });
    col().size(400.0, 200.0).child(el().size(400.0, 20.0).key("above")).child(terminal_view(s.term.as_ref().unwrap(), cx.env().scale, hooks).h(180.0))
}

fn runtime() -> (Runtime<State>, Terminal) {
    let term = Terminal::new(Config { padding: [0.0, 0.0], ..Config::default() });
    let mut rt = Runtime::new(State { term: Some(term.clone()), ..Default::default() }, view, (400.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    (rt, term)
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
    }
    rt.frame(1.0 / 60.0);
}

/// A point in cell (`col`, `row`) of the terminal, which sits 20 points down.
fn at(term: &Terminal, col: f32, row: f32) -> (f32, f32) {
    let (cw, ch) = term.cell_px();
    (col * cw as f32, 20.0 + row * ch as f32)
}

#[test]
fn a_click_focuses_and_typing_reaches_the_program_through_the_hook() {
    let (mut rt, term) = runtime();
    let (x, y) = at(&term, 2.0, 1.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.pressed, 1);
    assert_eq!(rt.state.focus, [true], "pressing took the keyboard");
    assert!(term.is_focused());
    type_text(&mut rt, "ls");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.key(KeyEvent { key: Key::Up, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.sent, b"ls\r\x1b[A");
}

#[test]
fn the_apps_chords_are_swallowed_before_the_terminal_sees_them() {
    let (mut rt, term) = runtime();
    let (x, y) = at(&term, 1.0, 1.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.key(KeyEvent { key: Key::Text("T".into()), mods: Mods { ctrl: true, shift: true, ..Default::default() } });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.swallowed, 1);
    assert!(rt.state.sent.is_empty());
}

#[test]
fn dragging_selects_text_and_a_tracking_program_gets_the_mouse_instead() {
    let (mut rt, term) = runtime();
    term.write(b"hello world\r\nsecond line");
    let (x0, y0) = at(&term, 0.25, 0.5);
    let (x1, y1) = at(&term, 4.75, 0.5);
    rt.pointer_down(x0, y0);
    rt.pointer_move(x1, y1);
    rt.pointer_up(x1, y1);
    rt.frame(1.0 / 60.0);
    assert_eq!(term.selection_text().as_deref(), Some("hello"));
    assert!(rt.state.sent.is_empty(), "a shell is sent nothing");

    term.clear_selection();
    term.write(b"\x1b[?1000h\x1b[?1006h");
    let (x, y) = at(&term, 3.5, 1.5);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(String::from_utf8(std::mem::take(&mut rt.state.sent)).unwrap(), "\x1b[<0;4;2M\x1b[<0;4;2m");
    assert_eq!(term.selection_text(), None);
}

fn runtime_with(config: Config) -> (Runtime<State>, Terminal) {
    let term = Terminal::new(config);
    let mut rt = Runtime::new(State { term: Some(term.clone()), ..Default::default() }, view, (400.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    (rt, term)
}

#[test]
fn the_inset_takes_its_room_from_the_grid_and_the_program_is_told_the_size_once() {
    let (mut rt, term) = runtime_with(Config { padding: [12.0, 8.0], ..Config::default() });
    let (cw, ch) = term.cell_px();
    assert_eq!(term.size(), (((400 - 2 * 12) / cw) as u16, ((180 - 2 * 8) / ch) as u16), "12 pt each side across, 8 pt top and bottom");
    assert_eq!(rt.state.resizes, 1, "the program is told when the view first fills its slot");
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.resizes, 1, "and not again while nothing changes");
    let (bare, bare_term) = runtime_with(Config { padding: [0.0, 0.0], ..Config::default() });
    assert!(bare_term.size().0 >= term.size().0 && bare_term.size().1 >= term.size().1, "the inset costs columns and rows, never gains them");
    assert_eq!(bare.state.resizes, 1);
}

#[test]
fn a_program_reflows_when_the_inset_narrows_the_grid() {
    let (_rt, term) = runtime_with(Config { padding: [12.0, 8.0], ..Config::default() });
    term.resize(20, 5);
    term.write(b"abcdefghijklmnopqrstuvwxyz0123");
    term.resize(10, 5);
    assert_eq!(term.screen_text().join("").replace(' ', ""), "abcdefghijklmnopqrstuvwxyz0123", "the wrapped line reflows to the new width and loses nothing");
}

/// What a wheel or a key does to the terminal's cursor (it scrolls out of the view and back) is what the input method's anchor in the view reads. A handler that leaves the view as it was while the anchor
/// moved leaves the input method where the cursor was until the next commit (Rune's debug check names it: "called Tx::live_only, but the view built something else after it").
#[test]
fn scrolling_and_typing_leave_the_input_methods_anchor_where_the_cursor_is() {
    let (mut rt, term) = runtime();
    rt.set_wheel_glide(false);
    let (x, y) = at(&term, 2.0, 1.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    term.write("line\r\n".repeat(120).as_bytes());
    term.write(b"$ ");
    // The same moment of the window, built again, so that each step below starts from a commit a quarter second old.
    let settle = |rt: &mut Runtime<State>| {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
        rt.frame(0.5);
    };
    settle(&mut rt);
    assert!(term.cursor_rect().is_some(), "the cursor is in view at the bottom");
    for notch in 0..40 {
        rt.wheel_event(WheelEvent::new(0.0, 40.0).at(x, y));
        rt.frame(1.0 / 60.0);
        rt.frame(0.5);
        assert_eq!(rt.live_only_warnings(), &[] as &[String], "scrolling back, notch {notch}");
    }
    assert!(term.cursor_rect().is_none(), "scrolled far back, the cursor is out of view");
    for notch in 0..40 {
        rt.wheel_event(WheelEvent::new(0.0, -40.0).at(x, y));
        rt.frame(1.0 / 60.0);
        rt.frame(0.5);
        assert_eq!(rt.live_only_warnings(), &[] as &[String], "scrolling forward, notch {notch}");
    }
    assert!(term.cursor_rect().is_some(), "scrolled forward again, the wheel alone brought the cursor back into view");
    for _ in 0..40 {
        rt.wheel_event(WheelEvent::new(0.0, 40.0).at(x, y));
        rt.frame(1.0 / 60.0);
    }
    assert!(term.cursor_rect().is_none(), "scrolled back once more");
    settle(&mut rt);
    rt.key(KeyEvent { key: Key::Text("a".into()), mods: Mods::default() });
    rt.frame(1.0 / 60.0);
    rt.frame(0.5);
    assert!(term.cursor_rect().is_some(), "typing brings the view back to the cursor");
    assert_eq!(rt.live_only_warnings(), &[] as &[String], "typing after scrolling back");
}

/// The wheel is the hot path: once the cursor is out of view the anchor does not move, and no notch builds the window's view again.
#[test]
fn a_wheel_that_leaves_the_anchor_alone_does_not_build_the_view() {
    let (mut rt, term) = runtime();
    rt.set_wheel_glide(false);
    rt.check_live_only(false);
    let (x, y) = at(&term, 2.0, 1.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    term.write("line\r\n".repeat(120).as_bytes());
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    for _ in 0..5 {
        rt.wheel_event(WheelEvent::new(0.0, 40.0).at(x, y));
        rt.frame(1.0 / 60.0);
    }
    assert!(term.cursor_rect().is_none(), "the cursor has left the view");
    let skipped = rt.live_only_events();
    for _ in 0..20 {
        rt.wheel_event(WheelEvent::new(0.0, 40.0).at(x, y));
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.live_only_events(), skipped + 20, "each notch left the view as it was");
}
