//! The TCP ports the programs of a terminal listen on, on this computer: the dev server an agent started is on :5173.
//!
//! A terminal's *own* process tree only: the terminal's program (the pid the core's record holds) and everything that descends from it by parent. A port of a process that is not in that
//! tree is never attributed to the terminal, and only sockets in the LISTEN state count. Nothing here starts a program: Linux reads `/proc` (`proc`), macOS asks the kernel through
//! `libc` (`mac`); anywhere else nothing is found. It blocks on the disk and so is called from a worker, never the window's thread (`rundr_feature_ports`).

use std::net::IpAddr;

#[cfg(target_os = "linux")]
mod proc;

#[cfg(target_os = "macos")]
mod mac;

/// What the window says for a listener bound to this computer's loopback or to every interface.
pub const LOCALHOST: &str = "localhost";

/// A listening port of a terminal's process tree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    pub port: u16,
    /// Where it can be reached: `localhost` for the loopback and for every interface (`0.0.0.0`, `::`), else the address it is bound to (an IPv6 one in brackets).
    pub host: String,
    /// The name of the program that listens (its `comm`: at most 15 characters on Linux).
    pub process: String,
}

impl Port {
    /// `host:port`, what is copied.
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// The address the browser opens.
    pub fn url(&self) -> String {
        format!("http://{}", self.address())
    }
}

/// What a listener bound to `addr` is called: this computer for the loopback (`127.0.0.1`, `::1`) and for every interface (`0.0.0.0`, `::`), else the address itself. A mapped IPv4 address
/// (`::ffff:10.0.0.1`) is the IPv4 one.
pub fn host_of(addr: IpAddr) -> String {
    let addr = match addr {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    };
    match addr {
        IpAddr::V4(a) if a.is_unspecified() || a == std::net::Ipv4Addr::LOCALHOST => LOCALHOST.to_owned(),
        IpAddr::V6(a) if a.is_unspecified() || a == std::net::Ipv6Addr::LOCALHOST => LOCALHOST.to_owned(),
        IpAddr::V4(a) => a.to_string(),
        IpAddr::V6(a) => format!("[{a}]"),
    }
}

/// One entry for each port: the listeners found (`addr`, `port`, `process`) are merged so that a server bound to both `0.0.0.0` and `::` is one port, and a port that
/// is reachable as `localhost` says so even if it is also bound to another interface. Sorted by port.
pub fn merge(found: impl IntoIterator<Item = (IpAddr, u16, String)>) -> Vec<Port> {
    let mut ports: Vec<Port> = Vec::new();
    for (addr, port, process) in found {
        let host = host_of(addr);
        match ports.iter_mut().find(|p| p.port == port) {
            Some(p) if p.host == LOCALHOST => {}
            Some(p) if host == LOCALHOST || host < p.host => {
                p.host = host;
                p.process = process;
            }
            Some(_) => {}
            None => ports.push(Port { port, host, process }),
        }
    }
    ports.sort();
    ports
}

/// The listening ports of each terminal's process tree, for `(key, pid)` of this computer's terminals: one answer for each key, in the order asked, empty for a terminal whose
/// processes are gone. A pid that is not a real terminal's program (0 and 1: the root of every process) finds nothing.
pub fn probe(terminals: &[(String, u64)]) -> Vec<(String, Vec<Port>)> {
    let roots: Vec<(String, u32)> = terminals.iter().map(|(key, pid)| (key.clone(), u32::try_from(*pid).ok().filter(|p| *p > 1).unwrap_or(0))).collect();
    probe_roots(&roots)
}

#[cfg(target_os = "linux")]
fn probe_roots(roots: &[(String, u32)]) -> Vec<(String, Vec<Port>)> {
    proc::probe(roots)
}

#[cfg(target_os = "macos")]
fn probe_roots(roots: &[(String, u32)]) -> Vec<(String, Vec<Port>)> {
    mac::probe(roots)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn probe_roots(roots: &[(String, u32)]) -> Vec<(String, Vec<Port>)> {
    roots.iter().map(|(key, _)| (key.clone(), Vec::new())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn every_interface_and_the_loopback_are_localhost_and_another_address_is_itself() {
        let table = [
            ("0.0.0.0", "localhost"),
            ("::", "localhost"),
            ("127.0.0.1", "localhost"),
            ("::1", "localhost"),
            ("::ffff:127.0.0.1", "localhost"),
            ("::ffff:10.0.0.7", "10.0.0.7"),
            ("192.168.1.20", "192.168.1.20"),
            ("127.0.0.2", "127.0.0.2"),
            ("fe80::1", "[fe80::1]"),
        ];
        for (addr, want) in table {
            assert_eq!(host_of(ip(addr)), want, "{addr}");
        }
    }

    #[test]
    fn one_entry_for_each_port_and_a_reachable_localhost_wins() {
        let found = vec![
            (ip("192.168.1.20"), 5173, "vite".to_owned()),
            (ip("0.0.0.0"), 5173, "vite".to_owned()),
            (ip("::"), 5173, "vite".to_owned()),
            (ip("10.0.0.2"), 9229, "node".to_owned()),
            (ip("10.0.0.2"), 9229, "node".to_owned()),
            (ip("127.0.0.1"), 3000, "ruby".to_owned()),
        ];
        let ports = merge(found);
        let shown: Vec<String> = ports.iter().map(Port::address).collect();
        assert_eq!(shown, ["localhost:3000", "localhost:5173", "10.0.0.2:9229"]);
        assert_eq!(ports[2].url(), "http://10.0.0.2:9229");
    }

    #[test]
    fn the_root_of_every_process_is_never_a_terminals_tree() {
        let asked = [("a".to_owned(), 0), ("b".to_owned(), 1), ("c".to_owned(), u64::MAX)];
        let found = probe(&asked);
        assert_eq!(found, vec![("a".to_owned(), vec![]), ("b".to_owned(), vec![]), ("c".to_owned(), vec![])]);
    }
}
