//! The scenes of ports (`ports-*`): the three-pane window with ports put on the terminals directly. A scene looks at no process, so a render reads nothing of the computer it runs on.

use crate::{Port, PortsHost};
use rundr_kernel::host::SceneHost;
use rune::Tx;

/// What a scene needs of the window.
pub trait Scene: PortsHost + SceneHost {}

impl<T: PortsHost + SceneHost> Scene for T {}

fn port(port: u16, host: &str, process: &str) -> Port {
    Port { port, host: host.to_owned(), process: process.to_owned() }
}

/// The agent's terminal listens on one port (the dev server it started); another terminal on none.
pub fn one<H: Scene>(s: &mut H) {
    s.scene_from("split-three");
    s.ports_mut().pin("t2", vec![port(5173, "localhost", "vite")]);
}

/// Three ports in one terminal, one of them bound to one interface only, one in another terminal: the chip says "+2" and its menu lists them with the program of each.
pub fn several<H: Scene>(s: &mut H) {
    s.scene_from("split-three");
    s.ports_mut().pin("t2", vec![port(5173, "localhost", "vite"), port(8080, "192.168.1.20", "python3"), port(9229, "localhost", "node")]);
    s.ports_mut().pin("t1", vec![port(3000, "localhost", "ruby")]);
    let mut tx = Tx::default();
    crate::view::press(s, "p2", "t2", &mut tx);
}

/// The right press on the chip: its menu to open and to copy each address.
pub fn context<H: Scene>(s: &mut H) {
    s.scene_from("split-three");
    s.ports_mut().pin("t2", vec![port(5173, "localhost", "vite"), port(9229, "localhost", "node")]);
    let mut tx = Tx::default();
    crate::view::context(s, "p2", "t2", &mut tx);
}
