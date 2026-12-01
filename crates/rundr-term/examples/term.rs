//! A rune window running a local shell in a `rundr-term` terminal.
//!
//! `cargo run -p rundr-term --example term` opens it: type, resize, scroll back (wheel),
//! select (drag, double and triple click; copies on release), run `htop` or `vim` with the mouse.
//!
//! Headless (`-- --snap out.png`, `--script keys.json`), or with `RUNDR_TERM_SAMPLE=1`, it
//! shows a recorded ANSI sample instead of a shell, so output is the same every run
//! (`RUNDR_TERM_SHELL=1` runs the shell headless too, for scripts that type into it).
//! `RUNDR_TERM_BENCH=1` fills the screen with changing colored text every frame
//! (`--release -- --script scripts/bench.json --size 1700x1000 --scale 2`; the compositor
//! prints its CPU time per frame at the end).

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use rundr_term::{Config, Hooks, TermCompositor, Terminal, terminal_view};
use rune::{App, AppSpec, Cx, El, Ime, Tx, Waker, col};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, channel};

struct State {
    term: Terminal,
    pty: Option<Pty>,
    sample: bool,
    bench: Option<u64>,
}

struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    output: Receiver<Vec<u8>>,
}

fn config() -> Config {
    let mut config = Config::default();
    if let Ok(font) = std::env::var("RUNDR_TERM_FONT") {
        config.font_family = font;
    }
    if let Ok(size) = std::env::var("RUNDR_TERM_FONT_SIZE").map(|s| s.parse()) {
        config.font_size = size.unwrap_or(14.0);
    }
    config.option_as_alt = std::env::var("RUNDR_TERM_OPTION_AS_ALT").is_ok();
    config.cursor_blink = std::env::var("RUNDR_TERM_BLINK").is_ok();
    config
}

fn init() -> State {
    let bench = std::env::var("RUNDR_TERM_BENCH").is_ok().then_some(0);
    let shell = std::env::var("RUNDR_TERM_SHELL").is_ok();
    let sample = bench.is_none() && (std::env::var("RUNDR_TERM_SAMPLE").is_ok() || (rune::tooling::headless_run().is_some() && !shell));
    let term = Terminal::new(config());
    if sample {
        term.write(SAMPLE.as_bytes());
    }
    State { term, pty: None, sample, bench }
}

/// Starts the shell once rune hands over a waker for the reader thread.
fn setup(s: &mut State, wake: Waker) {
    if s.sample || s.bench.is_some() {
        return;
    }
    let (cols, rows) = s.term.size();
    let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).expect("open a pty");
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut command = CommandBuilder::new(shell);
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    if let Ok(dir) = std::env::current_dir() {
        command.cwd(dir);
    }
    let mut child = pair.slave.spawn_command(command).expect("spawn the shell");
    let mut reader = pair.master.try_clone_reader().expect("pty reader");
    let writer = pair.master.take_writer().expect("pty writer");
    let (tx, output) = channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
            wake();
        }
        let _ = child.wait();
        // An empty chunk says the shell ended.
        let _ = tx.send(Vec::new());
        wake();
    });
    s.pty = Some(Pty { master: pair.master, writer, output });
}

fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if let Some(frame) = &mut s.bench {
        *frame += 1;
        if *frame == 30 {
            eprintln!("bench: grid {:?}, cells {:?} px", s.term.size(), s.term.cell_px());
        }
        changed |= s.term.write(bench_screen(*frame, s.term.size()).as_bytes());
    }
    if let Some(pty) = &s.pty {
        // Headless frames come faster than a shell answers: give it a moment each.
        let mut next = if rune::tooling::headless_run().is_some() { pty.output.recv_timeout(std::time::Duration::from_millis(15)).ok() } else { pty.output.try_recv().ok() };
        while let Some(chunk) = next.take() {
            next = pty.output.try_recv().ok();
            if chunk.is_empty() {
                tx.quit();
                break;
            }
            changed |= s.term.write(&chunk);
        }
    }
    if let Some(title) = s.term.take_title() {
        tx.set_title(if title.is_empty() { "rundr-term".to_owned() } else { title });
    }
    for text in s.term.take_clipboard().into_iter().flatten() {
        tx.copy(text);
    }
    send(s);
    changed
}

/// Replies the terminal owes the shell and anything typed.
fn send(s: &mut State) {
    let bytes = s.term.take_outgoing();
    if let Some(pty) = &mut s.pty
        && !bytes.is_empty()
    {
        let _ = pty.writer.write_all(&bytes);
        let _ = pty.writer.flush();
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let hooks = Hooks::<State>::new()
        .on_input(|s, bytes| {
            if let Some(pty) = &mut s.pty {
                let _ = pty.writer.write_all(bytes);
                let _ = pty.writer.flush();
            }
        })
        .on_resize(|s, cols, rows| {
            if let Some(pty) = &s.pty {
                let _ = pty.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
            }
        })
        // The example has no dialog: only links that are what they say (and web or file) open; the app asks about the others.
        .on_link(|_, link, shown| {
            if let rundr_term::LinkTarget::External(target) = link
                && rundr_term::links::doubt(&target, shown).is_none()
            {
                rundr_term::links::open(&target);
            }
        });
    let bg = rune::color::hex("#21252b").expect("color");
    col().w_full().h_full().fill(bg).child(terminal_view(&s.term, cx.env().scale, hooks).grow(1.0))
}

fn on_ime(s: &mut State, ev: &Ime, _tx: &mut Tx) -> bool {
    let taken = s.term.ime(ev);
    send(s);
    taken
}

fn main() {
    let spec = AppSpec::<State> { setup: Some(setup), poll: Some(poll), ..AppSpec::new("rundr-term", (1000.0, 640.0), init, view) };
    App::new(spec).compositor(TermCompositor::new()).on_ime(on_ime).run();
}

/// A screenful that changes every frame: 256-color text over 256-color backgrounds.
fn bench_screen(frame: u64, (cols, rows): (u16, u16)) -> String {
    let mut out = String::from("\x1b[H");
    for y in 0..rows as u64 {
        for x in 0..cols as u64 {
            let (fg, bg) = ((frame + x + y * 3) % 256, (frame * 7 + y + x / 4) % 256);
            let ch = (b'!' + ((x + y + frame) % 90) as u8) as char;
            out.push_str(&format!("\x1b[38;5;{fg};48;5;{bg}m{ch}"));
        }
        if y + 1 < rows as u64 {
            out.push_str("\x1b[0m\r\n");
        }
    }
    out
}

/// What the headless run shows: colors, styles, box drawing, blocks, wide characters, a cursor.
const SAMPLE: &str = concat!(
    "\x1b[2J\x1b[H\x1b]2;rundr-term sample\x07",
    "\x1b[1mrundr-term\x1b[0m  libghostty-vt on a rune compositor slot\r\n\r\n",
    // The 16 colors, normal over bright.
    "\x1b[40m  \x1b[41m  \x1b[42m  \x1b[43m  \x1b[44m  \x1b[45m  \x1b[46m  \x1b[47m  \x1b[0m ",
    "\x1b[100m  \x1b[101m  \x1b[102m  \x1b[103m  \x1b[104m  \x1b[105m  \x1b[106m  \x1b[107m  \x1b[0m\r\n",
    "\x1b[31mred\x1b[0m \x1b[32mgreen\x1b[0m \x1b[33myellow\x1b[0m \x1b[34mblue\x1b[0m \x1b[35mmagenta\x1b[0m \x1b[36mcyan\x1b[0m ",
    "\x1b[91mbright red\x1b[0m \x1b[92mbright green\x1b[0m \x1b[94mbright blue\x1b[0m\r\n",
    // Styles.
    "\x1b[1mbold\x1b[0m \x1b[2mfaint\x1b[0m \x1b[3mitalic\x1b[0m \x1b[1;3mbold italic\x1b[0m \x1b[4munderline\x1b[0m \x1b[9mstrike\x1b[0m ",
    "\x1b[7minverse\x1b[0m \x1b[4;9;31mall three\x1b[0m\r\n",
    // 256 and truecolor ramps.
    "\x1b[48;5;16m \x1b[48;5;52m \x1b[48;5;88m \x1b[48;5;124m \x1b[48;5;160m \x1b[48;5;196m \x1b[48;5;202m \x1b[48;5;208m \x1b[48;5;214m \x1b[48;5;220m \x1b[48;5;226m \x1b[0m  ",
    "\x1b[48;2;255;0;0m \x1b[48;2;255;128;0m \x1b[48;2;255;255;0m \x1b[48;2;0;255;0m \x1b[48;2;0;255;255m \x1b[48;2;0;0;255m \x1b[48;2;255;0;255m \x1b[0m  ",
    "\x1b[38;2;215;153;33mtruecolor amber\x1b[0m\r\n\r\n",
    // Box drawing: light, heavy, double, rounded, mixed, and a table.
    "┌──────┬──────┐ ┏━━━━━━┳━━━━━━┓ ╔══════╦══════╗ ╭──────┬──────╮ ┍━━━━━┯━━━━━┑\r\n",
    "│ one  │ two  │ ┃ one  ┃ two  ┃ ║ one  ║ two  ║ │ one  │ two  │ │ mix │ ed  │\r\n",
    "├──────┼──────┤ ┣━━━━━━╋━━━━━━┫ ╠══════╬══════╣ ├──────┼──────┤ ┝━━━━━┿━━━━━┥\r\n",
    "│ ┌──┐ │ ▒▒▒▒ │ ┃ ┏━━┓ ┃ ░░░░ ┃ ║ ╔══╗ ║ ▓▓▓▓ ║ │ ╭──╮ │ ┈┈┈┈ │ ┕━━━━━┷━━━━━┙\r\n",
    "└──────┴──────┘ ┗━━━━━━┻━━━━━━┛ ╚══════╩══════╝ ╰──────┴──────╯ ▁▂▃▄▅▆▇█ ▏▎▍▌▋▊▉█ ▀▄▌▐▖▗▘▝▙▛▜▟\r\n\r\n",
    // Wide characters, emoji, combining marks.
    "中文字符 日本語のテキスト 한국어 \x1b[1m全角\x1b[0m\x1b[4mｗｉｄｅ\x1b[0m  a中b文c\r\n",
    "😀 🚀 ✅ ❤️ 🇳🇱 👨‍👩‍👧 e\u{0301} n\u{0303} ⚡ ★ ✓ → λ ∑ ≠ ⠿\r\n",
    "\x1b[38;5;240m\u{e0b0}\x1b[42;30m main \x1b[0;32m\u{e0b0}\x1b[0m  \x1b[44m cmd \x1b[34;49m\u{e0b0}\x1b[0m  \u{e0b2}\u{e0b6} \u{e0b4}\u{e0b8}\u{e0bc}\u{e0ba}\u{e0be}\r\n\r\n",
    "$ \x1b[7m \x1b[0m"
);
