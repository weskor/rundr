//! Rune's input events as libghostty-vt's: a key press described once, for Ghostty to encode
//! in whatever mode the program asked for (as herdr-app's `key_bytes`), and wheel deltas as
//! whole lines.

use crate::vt::Vt;
use crate::win32_keys;
use ghostty_sys::*;
use rune::{GesturePhase, Key, KeyEvent, Mods, PhysicalKeyCode};

/// The modifiers a program sees: Super is Command on macOS, the Windows key elsewhere.
pub(crate) fn ghostty_mods(m: Mods) -> GhosttyMods {
    let mut mods: GhosttyMods = 0;
    if m.shift {
        mods |= GHOSTTY_MODS_SHIFT as GhosttyMods;
    }
    if m.ctrl {
        mods |= GHOSTTY_MODS_CTRL as GhosttyMods;
    }
    if m.alt {
        mods |= GHOSTTY_MODS_ALT as GhosttyMods;
    }
    if m.logo {
        mods |= GHOSTTY_MODS_SUPER as GhosttyMods;
    }
    mods
}

/// What a key press sends to the program, or `None` for a key a terminal has no use for.
/// `physical` and `base` are `Tx::physical_key` and `Tx::key_base`: with them a layout that
/// types other characters still presses the same key; without (scripts, other platforms) the
/// key is worked out from the character it types.
pub fn key_bytes(vt: &mut Vt, ev: &KeyEvent, physical: Option<PhysicalKeyCode>, base: Option<char>) -> Option<Vec<u8>> {
    let m = ev.mods;
    if matches!(ev.key, Key::Enter) && vt.win32.on && (m.shift || m.ctrl || m.alt) && vt.kitty_keyboard_flags() == 0 {
        return Some(win32_keys::enter(m.shift, m.ctrl, m.alt));
    }
    let mut mods = ghostty_mods(m);
    let (key, unshifted, text): (GhosttyKey, Option<char>, Option<&str>) = match &ev.key {
        Key::Text(t) => {
            let first = t.chars().next();
            let derived = first.and_then(from_char);
            let key = physical.and_then(from_physical).or(derived.map(|d| d.0))?;
            // Shift-; types ":": the key is `;` pressed with Shift, which `shifted` restores
            // when no physical key says so.
            if physical.is_none() && derived.is_some_and(|d| d.1) {
                mods |= GHOSTTY_MODS_SHIFT as GhosttyMods;
            }
            (key, base.or(derived.and_then(|d| d.2)), Some(t.as_str()))
        }
        Key::Command(c) => {
            let derived = from_char(*c);
            let key = physical.and_then(from_physical).or(derived.map(|d| d.0))?;
            (key, base.or(derived.and_then(|d| d.2)).or(Some(*c)), None)
        }
        Key::Enter => (GHOSTTY_KEY_ENTER, None, None),
        Key::Tab => (GHOSTTY_KEY_TAB, None, None),
        Key::Escape => (GHOSTTY_KEY_ESCAPE, None, None),
        Key::Backspace => (GHOSTTY_KEY_BACKSPACE, None, None),
        Key::Delete => (GHOSTTY_KEY_DELETE, None, None),
        Key::Insert => (GHOSTTY_KEY_INSERT, None, None),
        Key::Home => (GHOSTTY_KEY_HOME, None, None),
        Key::End => (GHOSTTY_KEY_END, None, None),
        Key::PageUp => (GHOSTTY_KEY_PAGE_UP, None, None),
        Key::PageDown => (GHOSTTY_KEY_PAGE_DOWN, None, None),
        Key::Up => (GHOSTTY_KEY_ARROW_UP, None, None),
        Key::Down => (GHOSTTY_KEY_ARROW_DOWN, None, None),
        Key::Left => (GHOSTTY_KEY_ARROW_LEFT, None, None),
        Key::Right => (GHOSTTY_KEY_ARROW_RIGHT, None, None),
        Key::Function(n @ 1..=24) => (GHOSTTY_KEY_F1 + (*n - 1) as GhosttyKey, None, None),
        _ => return None,
    };
    // macOS translates Option into text unless it is configured as Alt. That text can be
    // ASCII too (Slovenian Shift-Option-2 -> "@"). Other platforms keep Alt shortcuts unless
    // they produced non-ASCII text.
    let mut consumed = mods & GHOSTTY_MODS_SHIFT as GhosttyMods;
    if m.alt && !(cfg!(target_os = "macos") && vt.option_as_alt) && text.is_some_and(|t| !t.is_empty() && (cfg!(target_os = "macos") || !t.is_ascii())) {
        consumed |= GHOSTTY_MODS_ALT as GhosttyMods;
    }
    Some(vt.encode_key(key, mods, consumed, text, unshifted))
}

/// The key a character is typed with: (key, whether Shift types it, the unshifted character).
fn from_char(c: char) -> Option<(GhosttyKey, bool, Option<char>)> {
    const SHIFTED: &[(char, char)] = &[
        ('~', '`'), ('!', '1'), ('@', '2'), ('#', '3'), ('$', '4'), ('%', '5'), ('^', '6'), ('&', '7'),
        ('*', '8'), ('(', '9'), (')', '0'), ('_', '-'), ('+', '='), ('{', '['), ('}', ']'), ('|', '\\'),
        (':', ';'), ('"', '\''), ('<', ','), ('>', '.'), ('?', '/'),
    ];
    if c == ' ' {
        return Some((GHOSTTY_KEY_SPACE, false, Some(' ')));
    }
    let (base, shifted) = match SHIFTED.iter().find(|(s, _)| *s == c) {
        Some((_, b)) => (*b, true),
        None => (c, c.is_ascii_uppercase()),
    };
    let base = base.to_ascii_lowercase();
    let code = match base {
        'a'..='z' => GHOSTTY_KEY_A + (base as u8 - b'a') as GhosttyKey,
        '0'..='9' => GHOSTTY_KEY_DIGIT_0 + (base as u8 - b'0') as GhosttyKey,
        '`' => GHOSTTY_KEY_BACKQUOTE,
        '\\' => GHOSTTY_KEY_BACKSLASH,
        '[' => GHOSTTY_KEY_BRACKET_LEFT,
        ']' => GHOSTTY_KEY_BRACKET_RIGHT,
        ',' => GHOSTTY_KEY_COMMA,
        '=' => GHOSTTY_KEY_EQUAL,
        '-' => GHOSTTY_KEY_MINUS,
        '.' => GHOSTTY_KEY_PERIOD,
        '\'' => GHOSTTY_KEY_QUOTE,
        ';' => GHOSTTY_KEY_SEMICOLON,
        '/' => GHOSTTY_KEY_SLASH,
        _ => return None,
    };
    Some((code, shifted, Some(base)))
}

/// A physical key (winit's names are the W3C codes Ghostty's keys are).
fn from_physical(code: PhysicalKeyCode) -> Option<GhosttyKey> {
    use PhysicalKeyCode as K;
    Some(match code {
        K::KeyA => GHOSTTY_KEY_A,
        K::KeyB => GHOSTTY_KEY_B,
        K::KeyC => GHOSTTY_KEY_C,
        K::KeyD => GHOSTTY_KEY_D,
        K::KeyE => GHOSTTY_KEY_E,
        K::KeyF => GHOSTTY_KEY_F,
        K::KeyG => GHOSTTY_KEY_G,
        K::KeyH => GHOSTTY_KEY_H,
        K::KeyI => GHOSTTY_KEY_I,
        K::KeyJ => GHOSTTY_KEY_J,
        K::KeyK => GHOSTTY_KEY_K,
        K::KeyL => GHOSTTY_KEY_L,
        K::KeyM => GHOSTTY_KEY_M,
        K::KeyN => GHOSTTY_KEY_N,
        K::KeyO => GHOSTTY_KEY_O,
        K::KeyP => GHOSTTY_KEY_P,
        K::KeyQ => GHOSTTY_KEY_Q,
        K::KeyR => GHOSTTY_KEY_R,
        K::KeyS => GHOSTTY_KEY_S,
        K::KeyT => GHOSTTY_KEY_T,
        K::KeyU => GHOSTTY_KEY_U,
        K::KeyV => GHOSTTY_KEY_V,
        K::KeyW => GHOSTTY_KEY_W,
        K::KeyX => GHOSTTY_KEY_X,
        K::KeyY => GHOSTTY_KEY_Y,
        K::KeyZ => GHOSTTY_KEY_Z,
        K::Digit0 => GHOSTTY_KEY_DIGIT_0,
        K::Digit1 => GHOSTTY_KEY_DIGIT_1,
        K::Digit2 => GHOSTTY_KEY_DIGIT_2,
        K::Digit3 => GHOSTTY_KEY_DIGIT_3,
        K::Digit4 => GHOSTTY_KEY_DIGIT_4,
        K::Digit5 => GHOSTTY_KEY_DIGIT_5,
        K::Digit6 => GHOSTTY_KEY_DIGIT_6,
        K::Digit7 => GHOSTTY_KEY_DIGIT_7,
        K::Digit8 => GHOSTTY_KEY_DIGIT_8,
        K::Digit9 => GHOSTTY_KEY_DIGIT_9,
        K::Backquote => GHOSTTY_KEY_BACKQUOTE,
        K::Backslash => GHOSTTY_KEY_BACKSLASH,
        K::BracketLeft => GHOSTTY_KEY_BRACKET_LEFT,
        K::BracketRight => GHOSTTY_KEY_BRACKET_RIGHT,
        K::Comma => GHOSTTY_KEY_COMMA,
        K::Equal => GHOSTTY_KEY_EQUAL,
        K::Minus => GHOSTTY_KEY_MINUS,
        K::Period => GHOSTTY_KEY_PERIOD,
        K::Quote => GHOSTTY_KEY_QUOTE,
        K::Semicolon => GHOSTTY_KEY_SEMICOLON,
        K::Slash => GHOSTTY_KEY_SLASH,
        K::IntlBackslash => GHOSTTY_KEY_INTL_BACKSLASH,
        K::Space => GHOSTTY_KEY_SPACE,
        K::Numpad0 => GHOSTTY_KEY_NUMPAD_0,
        K::Numpad1 => GHOSTTY_KEY_NUMPAD_1,
        K::Numpad2 => GHOSTTY_KEY_NUMPAD_2,
        K::Numpad3 => GHOSTTY_KEY_NUMPAD_3,
        K::Numpad4 => GHOSTTY_KEY_NUMPAD_4,
        K::Numpad5 => GHOSTTY_KEY_NUMPAD_5,
        K::Numpad6 => GHOSTTY_KEY_NUMPAD_6,
        K::Numpad7 => GHOSTTY_KEY_NUMPAD_7,
        K::Numpad8 => GHOSTTY_KEY_NUMPAD_8,
        K::Numpad9 => GHOSTTY_KEY_NUMPAD_9,
        K::NumpadAdd => GHOSTTY_KEY_NUMPAD_ADD,
        K::NumpadSubtract => GHOSTTY_KEY_NUMPAD_SUBTRACT,
        K::NumpadMultiply => GHOSTTY_KEY_NUMPAD_MULTIPLY,
        K::NumpadDivide => GHOSTTY_KEY_NUMPAD_DIVIDE,
        K::NumpadDecimal => GHOSTTY_KEY_NUMPAD_DECIMAL,
        K::NumpadEnter => GHOSTTY_KEY_NUMPAD_ENTER,
        K::NumpadEqual => GHOSTTY_KEY_NUMPAD_EQUAL,
        _ => return None,
    })
}

/// Whole lines to scroll for one wheel event. A touchpad sends many small moves: they add
/// up to a line before one scrolls (as in Zed), and each gesture starts from nothing. Kept
/// under a screen, so turning back is quick. Positive: toward older lines.
pub fn scroll_steps(scrolled: &mut f32, phase: GesturePhase, lines: f32, rows: f32) -> i32 {
    match phase {
        GesturePhase::Ended => return 0,
        GesturePhase::Began => *scrolled = 0.0,
        GesturePhase::Moved => {}
    }
    let before = scrolled.trunc() as i32;
    *scrolled += lines;
    let after = scrolled.trunc() as i32;
    *scrolled %= rows.max(1.0);
    after - before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    fn mods(shift: bool, ctrl: bool, alt: bool) -> Mods {
        Mods { shift, ctrl, alt, ..Default::default() }
    }

    /// A key as the shell hands it over: `Text` with what it typed, or a named key.
    fn send(vt: &mut Vt, key: Key, m: Mods, physical: Option<PhysicalKeyCode>, base: Option<char>) -> Vec<u8> {
        key_bytes(vt, &press(key, m), physical, base).unwrap_or_default()
    }

    #[test]
    fn typing_follows_the_programs_keyboard_modes() {
        use PhysicalKeyCode::*;
        // key, typed, physical, base, plain, kitty disambiguate (>1u), kitty report-all (>9u)
        type Row = (Key, Mods, Option<PhysicalKeyCode>, Option<char>, &'static [u8], &'static [u8], &'static [u8]);
        let text = |s: &str| Key::Text(s.into());
        let none = Mods::default();
        let rows: Vec<Row> = vec![
            (text("a"), none, Some(KeyA), Some('a'), b"a", b"a", b"\x1b[97u"),
            (text("A"), mods(true, false, false), Some(KeyA), Some('a'), b"A", b"A", b"\x1b[97;2u"),
            (text(":"), mods(true, false, false), Some(Semicolon), Some(';'), b":", b":", b"\x1b[59;2u"),
            (text("!"), mods(true, false, false), Some(Digit1), Some('1'), b"!", b"!", b"\x1b[49;2u"),
            (text(" "), none, Some(Space), Some(' '), b" ", b" ", b"\x1b[32u"),
            (Key::Text("c".into()), mods(false, true, false), Some(KeyC), Some('c'), b"\x03", b"\x1b[99;5u", b"\x1b[99;5u"),
            (Key::Escape, none, None, None, b"\x1b", b"\x1b[27u", b"\x1b[27u"),
            (Key::Enter, none, None, None, b"\r", b"\r", b"\x1b[13u"),
            (Key::Enter, mods(true, false, false), None, None, b"\x1b[27;2;13~", b"\x1b[13;2u", b"\x1b[13;2u"),
            (Key::Tab, none, None, None, b"\t", b"\t", b"\x1b[9u"),
            (Key::Tab, mods(true, false, false), None, None, b"\x1b[Z", b"\x1b[9;2u", b"\x1b[9;2u"),
            (Key::Backspace, none, None, None, b"\x7f", b"\x7f", b"\x1b[127u"),
            (Key::Up, none, None, None, b"\x1b[A", b"\x1b[A", b"\x1b[A"),
            (Key::Left, mods(false, true, false), None, None, b"\x1b[1;5D", b"\x1b[1;5D", b"\x1b[1;5D"),
            (Key::Function(1), none, None, None, b"\x1bOP", b"\x1b[P", b"\x1b[P"),
            (Key::Function(5), none, None, None, b"\x1b[15~", b"\x1b[15~", b"\x1b[15~"),
        ];
        let modes: [(&str, &[u8]); 3] = [("plain", b""), ("kitty >1u", b"\x1b[>1u"), ("kitty >9u", b"\x1b[>9u")];
        let mut wrong = Vec::new();
        for (m, (name, setup)) in modes.iter().enumerate() {
            for (key, md, physical, base, plain, dis, all) in &rows {
                let mut vt = Vt::new(20, 3);
                vt.write(setup);
                let want: &[u8] = [*plain, *dis, *all][m];
                let got = send(&mut vt, key.clone(), *md, *physical, *base);
                if got != want {
                    wrong.push(format!("{name:10} {key:?} {md:?} sent {:?}, Ghostty sends {:?}", String::from_utf8_lossy(&got), String::from_utf8_lossy(want)));
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn keys_without_a_physical_key_are_worked_out_from_what_they_type() {
        // A script's `type` has no physical key behind it.
        let mut vt = Vt::new(20, 3);
        assert_eq!(send(&mut vt, Key::Text("h".into()), Mods::default(), None, None), b"h");
        assert_eq!(send(&mut vt, Key::Text(":".into()), mods(false, false, false), None, None), b":");
        vt.write(b"\x1b[>9u");
        assert_eq!(send(&mut vt, Key::Text(":".into()), Mods::default(), None, None), b"\x1b[59;2u", "typed `:` is shift-;");
        assert_eq!(send(&mut vt, Key::Command('c'), Mods { ctrl: true, ..Default::default() }, None, None), b"\x1b[99;5u");
    }

    #[test]
    fn option_text_is_kept_unless_option_is_alt() {
        let mut vt = Vt::new(20, 3);
        let alt = mods(false, false, true);
        let typed = |vt: &mut Vt, t: &str| send(vt, Key::Text(t.into()), alt, Some(PhysicalKeyCode::KeyB), Some('b'));
        if cfg!(target_os = "macos") {
            assert_eq!(typed(&mut vt, "\u{222b}"), "\u{222b}".as_bytes(), "Option-B types an integral sign");
            vt.option_as_alt = true;
            assert_eq!(typed(&mut vt, "\u{222b}"), b"\x1bb", "and Alt-B with option as alt");
        } else {
            assert_eq!(typed(&mut vt, "b"), b"\x1bb");
        }
    }

    #[test]
    fn win32_input_mode_turns_modified_enter_into_a_windows_key_event() {
        let mut vt = Vt::new(20, 3);
        let shift_enter = |vt: &mut Vt| String::from_utf8(send(vt, Key::Enter, mods(true, false, false), None, None)).unwrap();
        assert_eq!(shift_enter(&mut vt), "\x1b[27;2;13~");
        vt.write(b"\x1b[?90");
        vt.write(b"01h");
        assert_eq!(shift_enter(&mut vt), "\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_");
        vt.write(b"\x1b[>1u");
        assert_eq!(shift_enter(&mut vt), "\x1b[13;2u", "kitty input takes precedence");
    }

    #[test]
    fn touchpad_moves_add_up_to_whole_lines() {
        use GesturePhase::*;
        let mut s = 0.0;
        assert_eq!(scroll_steps(&mut s, Began, 0.0, 40.0), 0);
        let total: i32 = (0..12).map(|_| scroll_steps(&mut s, Moved, 0.25, 40.0)).sum();
        assert_eq!(total, 3, "twelve quarter lines: not twelve lines");
        assert_eq!(scroll_steps(&mut s, Moved, 3.0, 40.0), 3, "a mouse wheel's notch");
        assert_eq!(scroll_steps(&mut s, Began, 0.0, 40.0), 0);
        assert_eq!(scroll_steps(&mut s, Moved, -0.5, 40.0), 0, "a new gesture forgets the last one's leftover");
        assert_eq!(scroll_steps(&mut s, Moved, -0.6, 40.0), -1);
        assert_eq!(scroll_steps(&mut s, Ended, 5.0, 40.0), 0);
    }
}
