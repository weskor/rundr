//! Ports: the TCP ports the programs of a terminal listen on, shown as a quiet chip in the pane's header ("localhost:5173", or the first and "+2"), in the tooltip of the agent's row in the
//! sidebar, and by the palette's "Open the port of this terminal…". A press opens `http://localhost:<port>` in the browser; a right press opens a menu under the chip that offers Copy address.
//!
//! **This computer only.** A terminal on another machine shows nothing (no remote probing). **A terminal's own programs only**: the finding (`rundr_shell::ports`) takes the process tree under
//! the terminal's pid and the LISTEN sockets those processes hold, so an unrelated process's port is never a terminal's. **Quiet**: the window looks at most every two seconds (`poll`), only
//! at the terminals of the space on screen and only while the window is shown (a hidden window does no work), on a worker; a port shows once two looks in a row found it and goes at
//! the first that does not (`looks`).

#![forbid(unsafe_code)]

mod poses;
mod looks;
mod poll;
pub mod scenes;
mod view;

use looks::Looks;
pub use rundr_shell::ports::Port;
use rundr_kernel::host::{Opener, SceneHost, ShellHost};
use rundr_kernel::registry::Area;
use rundr_ui::post::WorkIf;
use rundr_ui::story::Registry;
use rundr_ui::window::Effects;
use rune::Tx;
pub use view::chip;

/// What this feature asks of the window.
pub trait PortsHost: Effects + Opener + ShellHost {
    /// The feature's state, which the window owns.
    fn ports(&self) -> &Ports;

    fn ports_mut(&mut self) -> &mut Ports;

    /// The terminals of this computer worth looking at: `(address, pid)` of each terminal of the space on screen that the core says runs here. None for a terminal of another machine.
    fn port_targets(&self) -> Vec<(String, u64)>;

    /// The pane that has the keyboard and its terminal's address.
    fn focused(&self) -> Option<(String, String)>;

    /// Runs `work` on a thread of its own, named `name`; what it hands back draws a frame only when it says it changed something.
    fn spawn_check(&self, name: &str, work: WorkIf<Self>);

}

/// What the window keeps: when it looks, and what it found.
pub struct Ports {
    poll: poll::State,
    looks: Looks,
}

impl Default for Ports {
    fn default() -> Self {
        Ports { poll: poll::State::Resting { due: 0.0 }, looks: Looks::default() }
    }
}

impl Ports {
    /// The ports shown for the terminal at `address`.
    pub fn shown(&self, address: &str) -> &[Port] {
        self.looks.shown(address)
    }

    /// Shows `ports` for `address` (a scene's).
    pub fn pin(&mut self, address: &str, ports: Vec<Port>) {
        self.looks.pin(address, ports);
    }

    fn step(&mut self, event: poll::Event) -> Vec<poll::Effect> {
        poll::step(&mut self.poll, event)
    }
}

/// The terminals worth looking at, of `addresses` (the terminals of the space on screen): those of this computer (an address with a `/` is `machine/terminal`, on another machine, whose pid means
/// nothing here) that `pid_of` (the core's record) gives a pid.
pub fn targets(addresses: impl IntoIterator<Item = String>, pid_of: impl Fn(&str) -> Option<u64>) -> Vec<(String, u64)> {
    addresses.into_iter().filter(|a| !a.contains('/')).filter_map(|a| {
        let pid = pid_of(&a)?;
        Some((a, pid))
    }).collect()
}

/// The window was hidden or shown again: a hidden window looks at nothing.
pub fn visibility<H: PortsHost>(s: &mut H, shown: bool) {
    s.ports_mut().step(if shown { poll::Event::Shown } else { poll::Event::Hid });
}

/// Every poll, cheap: starts a look when one is due. True when what is shown changed (a look with nothing new draws no frame).
pub fn poll<H: PortsHost>(s: &mut H, tx: &mut Tx) -> bool {
    // A scene has no processes of its own to look at, and reads nothing of the computer it runs on.
    if s.seams_allowed() {
        return false;
    }
    let now = tx.clock();
    if s.ports_mut().step(poll::Event::Tick { now }).is_empty() {
        return false;
    }
    let targets = s.port_targets();
    if targets.is_empty() {
        return answered(s, Vec::new(), now);
    }
    s.spawn_check(
        "rundr-ports",
        Box::new(move |post| {
            let found = rundr_shell::ports::probe(&targets);
            post(Box::new(move |s: &mut H, tx: &mut Tx| answered(s, found, tx.clock())));
        }),
    );
    false
}

fn answered<H: PortsHost>(s: &mut H, found: Vec<(String, Vec<Port>)>, now: f64) -> bool {
    let ports = s.ports_mut();
    ports.step(poll::Event::Answered { now });
    ports.looks.note(found)
}

/// The tooltip line of an agent's row in the sidebar: where its terminal listens.
pub fn tip_line<H: PortsHost>(s: &H, address: &str) -> Option<String> {
    let ports = s.ports().shown(address);
    (!ports.is_empty()).then(|| format!("Listening on {}", ports.iter().map(|p| format!("{} ({})", p.address(), p.process)).collect::<Vec<_>>().join(", ")))
}

/// "Open the port of this terminal…": the only port of the focused terminal, or a menu of them under its chip.
pub fn open_focused<H: PortsHost>(s: &mut H, tx: &mut Tx) {
    let Some((pane, address)) = s.focused() else { return };
    match s.ports().shown(&address).len() {
        0 => s.toast("No port to open", "Nothing in this terminal listens on a port.", false),
        _ => view::press(s, &pane, &address, tx),
    }
}

/// The command and palette entry, the scenes and the `look.sh` area.
pub fn register<H: PortsHost + SceneHost + 'static>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    use rundr_kernel::command::cmd;
    r.command(cmd("terminal.open-port", &[], "Open the port of the focused terminal in the browser: the one it listens on, or a menu of them (this computer's terminals only)."));
    r.palette("Open the port of this terminal\u{2026}", "terminal.open-port", Some("pane.zoom"));
    r.scene("ports-one", scenes::one::<H>);
    r.scene("ports-several", scenes::several::<H>);
    r.scene("ports-context", scenes::context::<H>);
    r.area(Area { name: "ports", about: "ports: the chip in a pane's header, its menus", paths: &["crates/features/ports/", "crates/rundr-shell/src/ports"], scenes: &["ports-*"], stories: &[] });
}

#[cfg(test)]
mod poll_tests;

#[cfg(test)]
mod view_tests;

#[cfg(test)]
mod tests {
    use super::targets;

    /// Harm: a pid the core holds for a terminal on another machine means nothing here, and could be an unrelated process of this one.
    #[test]
    fn only_this_computers_terminals_with_a_pid_are_looked_at() {
        let pid = |a: &str| match a {
            "t1" => Some(4242),
            "vps/t7" => Some(77),
            _ => None,
        };
        let addresses = ["t1", "vps/t7", "t3"].map(str::to_owned);
        assert_eq!(targets(addresses, pid), vec![("t1".to_owned(), 4242)], "not the other machine's, not one the core gave no pid");
    }
}
