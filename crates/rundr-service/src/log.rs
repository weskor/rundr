//! What the engine prints: a plain, readable log, one line per event, run and refusal, with the time. This is the screen of the terminal the engine runs in (`hc attach rundr-automations`, `hc read
//! rundr-automations`): no colour, no cursor tricks, nothing that needs a terminal to read. The core keeps its scrollback bounded, so the log does not grow without end; the engine keeps none of it.

use rundr_automations::time;

/// The widest a line is: a terminal the core starts is 200 columns wide.
const WIDTH: usize = 190;

/// Somewhere the engine says what it does.
pub trait Log: Send + Sync {
    /// One line: `kind` is a short word (`forge`, `run`, `sent`, `held`, `refused`, `core`, `lease`), `text` the rest. The text is made one plain line here.
    fn line(&self, kind: &str, text: &str);
}

/// One line of plain text: no control character or line break, cut at the width a terminal has.
pub fn plain(text: &str, width: usize) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= width { flat } else { format!("{}...", flat.chars().take(width.saturating_sub(3)).collect::<String>()) }
}

/// Prints to the standard output with the time of day in the engine's zone.
pub struct Stdout {
    pub now: crate::Clock,
    /// The engine's zone: a name [`time::zone`] reads.
    pub zone: String,
}

impl Log for Stdout {
    fn line(&self, kind: &str, text: &str) {
        use std::io::Write as _;
        let tz = time::zone(Some(&self.zone), None).or_else(|_| time::zone(Some("UTC"), None));
        let stamp = tz.map_or_else(|_| (*self.now)().to_string(), |tz| time::clock_text((*self.now)(), &tz));
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{stamp}  {kind:<8} {}", plain(text, WIDTH));
        let _ = out.flush();
    }
}
