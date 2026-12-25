//! Linux: the listening sockets of a process tree, from `/proc` and nothing else (no `ss`, no `lsof`).
//!
//! `/proc/net/tcp` and `tcp6` list every TCP socket of the network namespace with its state and inode; `/proc/<pid>/fd/<n>` of a process is `socket:[inode]` for each socket it holds; and
//! `/proc/<pid>/stat` names the process and its parent. A terminal's ports are the LISTEN sockets (state `0A`) whose inode a process of the terminal's tree holds. The parsers are pure
//! (text in, values out) and the attribution is pure over what was read, so a rule such as "an unrelated process's port is never the terminal's" is a test with fixtures.

use super::{Port, merge};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The state a listening TCP socket has in `/proc/net/tcp` (`TCP_LISTEN`).
const LISTEN: &str = "0A";

/// A listening socket: where it is bound, and the inode a process holds it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listener {
    pub addr: IpAddr,
    pub port: u16,
    pub inode: u64,
}

/// The LISTEN sockets of `/proc/net/tcp` or `/proc/net/tcp6`: `sl local_address rem_address st tx:rx tr:when retrnsmt uid timeout inode ...` after a header. A line that is not that is skipped.
pub fn parse_net_tcp(text: &str) -> Vec<Listener> {
    text.lines().filter_map(listener).collect()
}

fn listener(line: &str) -> Option<Listener> {
    let mut f = line.split_whitespace();
    let (_sl, local, _remote, state) = (f.next()?, f.next()?, f.next()?, f.next()?);
    if state != LISTEN {
        return None;
    }
    let inode = f.nth(5)?.parse().ok().filter(|i| *i != 0)?;
    let (addr, port) = local.split_once(':')?;
    Some(Listener { addr: address(addr)?, port: u16::from_str_radix(port, 16).ok()?, inode })
}

/// An address as the kernel prints it: IPv4 one word, IPv6 four, each word the host's integer in hex (so its bytes are the host's order).
fn address(hex: &str) -> Option<IpAddr> {
    let word = |i: usize| hex.get(i * 8..i * 8 + 8).and_then(|w| u32::from_str_radix(w, 16).ok()).map(u32::to_ne_bytes);
    match hex.len() {
        8 => Some(IpAddr::V4(Ipv4Addr::from(word(0)?))),
        32 => {
            let mut bytes = [0u8; 16];
            for i in 0..4 {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&word(i)?);
            }
            Some(IpAddr::V6(Ipv6Addr::from(bytes)))
        }
        _ => None,
    }
}

/// A process: its pid, its parent's, its `comm` and when it started (clock ticks after boot: with the pid, what names one process and not a later one that got the number).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub start: Option<u64>,
}

/// `/proc/<pid>/stat`: `pid (comm) state ppid ...`. The name may hold spaces and parentheses, so it ends at the last `)`.
pub fn parse_stat(text: &str) -> Option<Process> {
    let (open, close) = (text.find('(')?, text.rfind(')')?);
    let pid = text.get(..open)?.trim().parse().ok()?;
    let mut rest = text.get(close + 1..)?.split_whitespace();
    let (_state, parent) = (rest.next()?, rest.next()?.parse().ok()?);
    // `starttime` is field 22 of the line; `state` (field 3) and `ppid` (field 4) are read, so it is the 18th after them.
    let start = rest.nth(17).and_then(|s| s.parse().ok());
    Some(Process { pid, parent, name: text.get(open + 1..close)?.to_owned(), start })
}

/// The inode of a `/proc/<pid>/fd` link that is a socket (`socket:[12345]`).
pub fn socket_inode(link: &str) -> Option<u64> {
    link.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()
}

/// The processes read, by pid, and who is whose child.
pub struct Procs {
    names: HashMap<u32, String>,
    starts: HashMap<u32, Option<u64>>,
    children: HashMap<u32, Vec<u32>>,
}

impl Procs {
    pub fn new(all: Vec<Process>) -> Procs {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for p in &all {
            children.entry(p.parent).or_default().push(p.pid);
        }
        let starts = all.iter().map(|p| (p.pid, p.start)).collect();
        Procs { names: all.into_iter().map(|p| (p.pid, p.name)).collect(), starts, children }
    }

    /// When `pid` started, as read with the list.
    pub fn start(&self, pid: u32) -> Option<u64> {
        self.starts.get(&pid).copied().flatten()
    }

    /// `root` and every process that descends from it, each once; none for a pid that is not running.
    pub fn tree(&self, root: u32) -> Vec<u32> {
        if !self.names.contains_key(&root) {
            return Vec::new();
        }
        let mut seen: HashSet<u32> = HashSet::from([root]);
        let mut order = vec![root];
        let mut at = 0;
        while let Some(&pid) = order.get(at) {
            at += 1;
            for child in self.children.get(&pid).into_iter().flatten() {
                if seen.insert(*child) {
                    order.push(*child);
                }
            }
        }
        order
    }
}

/// The ports `root`'s tree listens on: for each process of the tree, the sockets it holds (`held`) that are listeners.
pub fn attribute(procs: &Procs, root: u32, mut held: impl FnMut(u32) -> Vec<u64>, listeners: &[Listener]) -> Vec<Port> {
    let by_inode: HashMap<u64, &Listener> = listeners.iter().map(|l| (l.inode, l)).collect();
    let mut found = Vec::new();
    for pid in procs.tree(root) {
        for inode in held(pid) {
            if let Some(l) = by_inode.get(&inode) {
                found.push((l.addr, l.port, procs.names.get(&pid).cloned().unwrap_or_default()));
            }
        }
    }
    merge(found)
}

fn read_listeners() -> Vec<Listener> {
    ["/proc/net/tcp", "/proc/net/tcp6"].iter().filter_map(|p| std::fs::read_to_string(p).ok()).flat_map(|t| parse_net_tcp(&t)).collect()
}

fn read_processes() -> Procs {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))).filter_map(|e| parse_stat(&std::fs::read_to_string(e.path().join("stat")).ok()?)).collect();
    Procs::new(all)
}

/// The sockets a process holds, by inode. A process that ended, or is not ours to look at, holds none.
fn held_sockets(pid: u32) -> Vec<u64> {
    let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return Vec::new() };
    dir.flatten().filter_map(|e| socket_inode(std::fs::read_link(e.path()).ok()?.to_str()?)).collect()
}

/// What `read` found of a process that started at `start` (as the list read it), unless the start time read again now differs: the pid then names another process (the number was
/// reused between the list and the look at its sockets), whose sockets are nobody's of this terminal.
fn same_process(start: Option<u64>, read: impl FnOnce() -> Vec<u64>, start_now: impl FnOnce() -> Option<u64>) -> Vec<u64> {
    let held = read();
    if start == start_now() { held } else { Vec::new() }
}

fn start_now(pid: u32) -> Option<u64> {
    parse_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?.start
}

/// The listening ports of each root's tree. A root of 0 (no pid) has none.
pub fn probe(roots: &[(String, u32)]) -> Vec<(String, Vec<Port>)> {
    let listeners = read_listeners();
    let procs = if listeners.is_empty() { None } else { Some(read_processes()) };
    let mut held: HashMap<u32, Vec<u64>> = HashMap::new();
    roots
        .iter()
        .map(|(key, root)| {
            let ports = match &procs {
                Some(procs) if *root != 0 => attribute(procs, *root, |pid| held.entry(pid).or_insert_with(|| same_process(procs.start(pid), || held_sockets(pid), || start_now(pid))).clone(), &listeners),
                _ => Vec::new(),
            };
            (key.clone(), ports)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 5001 1 0000000000000000 100 0 0 10 0
   1: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 5002 1 0000000000000000 100 0 0 10 0
   2: 0100007F:E2A8 0100007F:1435 01 00000000:00000000 00:00000000 00000000  1000        0 5004 1 0000000000000000 20 4 30 10 -1
   3: 0100007F:8F5B 0100007F:1435 06 00000000:00000000 03:00000A1B 00000000     0        0 0 3 0000000000000000
   4: 1401A8C0:23E5 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 5007 1 0000000000000000 100 0 0 10 0
   garbage line
";

    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000000000000:1435 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 5003 1 0000000000000000 100 0 0 10 0
   1: 00000000000000000000000001000000:24EB 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 5005 1 0000000000000000 100 0 0 10 0
   2: 0000000000000000FFFF00000100007F:0BB8 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 5006 1 0000000000000000 100 0 0 10 0
   3: 0000000000000000FFFF00000100007F:E2A8 0000000000000000FFFF00000100007F:1435 01 00000000:00000000 00:00000000 00000000  1000        0 5008 1 0000000000000000 20 4 30 10 -1
";

    fn l(addr: &str, port: u16, inode: u64) -> Listener {
        Listener { addr: addr.parse().unwrap(), port, inode }
    }

    /// The kernel prints a host word, so these fixtures are the little-endian machines' (x86-64, arm64: every Linux target).
    #[test]
    #[cfg(target_endian = "little")]
    fn net_tcp_lists_the_listening_sockets_and_nothing_else() {
        assert_eq!(parse_net_tcp(TCP), vec![l("127.0.0.1", 5173, 5001), l("0.0.0.0", 22, 5002), l("192.168.1.20", 9189, 5007)], "established, closing and broken lines are not listeners");
        assert_eq!(parse_net_tcp(TCP6), vec![l("::", 5173, 5003), l("::1", 9451, 5005), l("::ffff:127.0.0.1", 3000, 5006)]);
        assert_eq!(parse_net_tcp(""), vec![]);
        assert_eq!(parse_net_tcp("  sl  local_address rem_address   st\n"), vec![]);
    }

    #[test]
    fn a_stat_line_names_the_process_and_its_parent_whatever_the_name_holds() {
        let table = [
            ("4242 (vite) S 4100 4242 4100 34816 4242 4194304 1 0 0 0", Some((4242, 4100, "vite"))),
            ("77 (Web Content) S 70 77 70 0 -1", Some((77, 70, "Web Content"))),
            ("9 (a) b) c (d) R 8 9", Some((9, 8, "a) b) c (d"))),
            ("12 (kworker/0:1-eve) I 2 0 0", Some((12, 2, "kworker/0:1-eve"))),
            ("no brackets here", None),
            ("12 (x) S", None),
            ("x (x) S 1", None),
        ];
        for (text, want) in table {
            let got = parse_stat(text).map(|p| (p.pid, p.parent, p.name));
            assert_eq!(got, want.map(|(p, pp, n)| (p, pp, n.to_owned())), "{text}");
        }
    }

    #[test]
    fn a_stat_line_has_its_start_time_after_boot_and_one_that_is_too_short_has_none() {
        let line = "4242 (a b) S 4100 4242 4100 34816 4242 4194304 1 0 0 0 0 0 0 0 20 0 1 0 987654 1000 100";
        assert_eq!(parse_stat(line).unwrap().start, Some(987654));
        assert_eq!(parse_stat("4242 (x) S 4100 4242").unwrap().start, None);
    }

    /// Harm: a pid that was reused between the list of processes and the look at its sockets is another process, and its ports are not this terminal's.
    #[test]
    fn the_sockets_of_a_pid_that_changed_process_while_they_were_read_are_dropped() {
        assert_eq!(same_process(Some(500), || vec![5001], || Some(500)), [5001], "the same process, read twice");
        assert!(same_process(Some(500), || vec![5001], || Some(731)).is_empty(), "another process got the pid");
        assert!(same_process(Some(500), || vec![5001], || None).is_empty(), "it ended while its sockets were read");
    }

    #[test]
    fn only_a_socket_link_has_an_inode() {
        assert_eq!(socket_inode("socket:[5001]"), Some(5001));
        for not in ["pipe:[5001]", "anon_inode:[eventpoll]", "/dev/null", "socket:[x]", "socket:[5001", ""] {
            assert_eq!(socket_inode(not), None, "{not}");
        }
    }

    fn procs() -> Procs {
        let p = |pid, parent, name: &str| Process { pid, parent, name: name.to_owned(), start: Some(u64::from(pid) * 10) };
        // 100 is a terminal's shell: it started 101 (a dev server), which started 102 (a worker), and 103 which ended its own child. 200 is another terminal's shell, 300 is not
        // in either (a daemon, adopted by init), and 400's parent is 400 (a loop in the table the kernel never makes, but a pid read late may seem to make).
        Procs::new(vec![p(1, 0, "init"), p(100, 1, "bash"), p(101, 100, "vite"), p(102, 101, "node"), p(103, 100, "sh"), p(200, 1, "bash"), p(201, 200, "ruby"), p(300, 1, "postgres"), p(400, 400, "odd")])
    }

    #[test]
    fn a_tree_is_the_process_and_all_that_descend_from_it_and_a_gone_process_has_none() {
        let procs = procs();
        assert_eq!(procs.tree(100), vec![100, 101, 103, 102]);
        assert_eq!(procs.tree(102), vec![102]);
        assert_eq!(procs.tree(400), vec![400], "a loop ends");
        assert_eq!(procs.tree(999), Vec::<u32>::new());
    }

    /// Harm: a port is attributed to the terminal it belongs to and to no other. The listeners of 5001..5006 are all on the computer; each terminal sees only the ones its own tree holds.
    #[test]
    fn the_ports_of_an_unrelated_process_are_never_attributed_to_a_terminal() {
        let listeners = vec![l("127.0.0.1", 5173, 5001), l("0.0.0.0", 9229, 5002), l("127.0.0.1", 3000, 5003), l("0.0.0.0", 5432, 5004)];
        // 101 (vite) holds 5001, 102 (node) 5002, 201 (ruby, in the other terminal) 5003, 300 (a daemon) 5004; 100 holds a connection (5009) that is no listener.
        let held = |pid: u32| match pid {
            100 => vec![5009],
            101 => vec![5001, 5009],
            102 => vec![5002],
            201 => vec![5003],
            300 => vec![5004],
            _ => vec![],
        };
        let procs = procs();
        let shown = |root| attribute(&procs, root, held, &listeners).iter().map(|p| format!("{} {}", p.address(), p.process)).collect::<Vec<_>>();
        assert_eq!(shown(100), ["localhost:5173 vite", "localhost:9229 node"]);
        assert_eq!(shown(200), ["localhost:3000 ruby"]);
        assert_eq!(shown(300), ["localhost:5432 postgres"]);
        assert_eq!(shown(102), ["localhost:9229 node"], "a terminal whose program is the worker sees only its own");
        assert!(shown(103).is_empty(), "no listener in the tree, so none");
        assert!(shown(999).is_empty(), "a process that is gone holds nothing, whatever pid it had");
    }

    /// The real kernel: a listener this process holds is found for this process's tree, and is not found for the tree of a child that does not hold it.
    #[test]
    fn the_kernel_attributes_a_listening_socket_to_the_process_that_holds_it_and_to_its_parents_tree_only() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let mut sleeper = std::process::Command::new("/bin/sleep").arg("30").stdin(std::process::Stdio::null()).spawn().unwrap();
        let (me, child) = (std::process::id(), sleeper.id());
        let found = probe(&[("me".into(), me), ("child".into(), child), ("none".into(), 0)]);
        let _ = sleeper.kill();
        let _ = sleeper.wait();
        assert!(found[0].1.iter().any(|p| p.port == port && p.host == "localhost"), "{:?}", found[0]);
        assert!(found[1].1.iter().all(|p| p.port != port), "the child does not hold the socket: {:?}", found[1]);
        assert!(found[2].1.is_empty());
    }
}
