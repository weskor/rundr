//! macOS: the listening sockets of a process tree, from `libproc` (`proc_listchildpids`, `proc_pidinfo`, `proc_pidfdinfo`).
//!
//! **This has compiled for macOS (`scripts/mac.sh`) and has never run on a Mac.** `libc` has no `socket_fdinfo`, so the few fields that are read are taken from the bytes the kernel
//! writes at the offsets the layout of `bsd/sys/proc_info.h` gives them (`socket_fdinfo` is a 24-byte `proc_fileinfo` and then a `socket_info`; see the constants), and an answer that
//! is not a TCP socket in the LISTEN state, or is too short, is not a port.

use super::{Port, merge};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// `PROC_PIDFDSOCKETINFO`: the flavour of `proc_pidfdinfo` that gives a socket's `socket_fdinfo`.
const PROC_PIDFDSOCKETINFO: i32 = 3;
/// More than `sizeof(struct socket_fdinfo)` (792): the kernel writes its own size.
const BUFFER: usize = 1024;
/// `sizeof(struct proc_fileinfo)`: `socket_info` follows it.
const FILEINFO: usize = 24;
/// `socket_info.soi_kind`: at 232: after `soi_stat` (136), `soi_so` and `soi_pcb` (16), three ints (12), eight shorts (16), `soi_oobmark` (4) and two `sockbuf_info` (48); its pad (4) and then the union at 240.
const SOI_KIND: usize = FILEINFO + 232;
const SOCKINFO_TCP: i32 = 2;
/// `tcp_sockinfo` is at the union (`socket_info.soi_proto`, 240); it starts with an `in_sockinfo`: `insi_fport`, `insi_lport` (4), `insi_vflag` (24), `insi_laddr` (48, 16 bytes).
const TCPSI: usize = FILEINFO + 240;
const LPORT: usize = TCPSI + 4;
const VFLAG: usize = TCPSI + 24;
const LADDR: usize = TCPSI + 48;
/// `tcpsi_state` follows the 80-byte `in_sockinfo`.
const STATE: usize = TCPSI + 80;
/// `TSI_S_LISTEN`.
const TSI_S_LISTEN: i32 = 1;
const INI_IPV4: u8 = 0x1;
const INI_IPV6: u8 = 0x2;
/// The most processes one tree is walked to (a runaway fork must not hold the worker).
const MOST: usize = 4096;

fn int(bytes: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The listener a `socket_fdinfo` describes: its bound address and port, when it is a TCP socket in the LISTEN state.
fn listener(bytes: &[u8]) -> Option<(IpAddr, u16)> {
    if int(bytes, SOI_KIND)? != SOCKINFO_TCP || int(bytes, STATE)? != TSI_S_LISTEN {
        return None;
    }
    // The port is kept in network order in the first two bytes of its `int`.
    let port = u16::from_be_bytes([*bytes.get(LPORT)?, *bytes.get(LPORT + 1)?]);
    let addr = bytes.get(LADDR..LADDR + 16)?;
    let addr = match *bytes.get(VFLAG)? {
        v if v & INI_IPV4 != 0 => IpAddr::V4(Ipv4Addr::new(addr[12], addr[13], addr[14], addr[15])),
        v if v & INI_IPV6 != 0 => IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(addr).ok()?)),
        _ => return None,
    };
    (port != 0).then_some((addr, port))
}

/// The children of `pid`.
fn children(pid: i32) -> Vec<i32> {
    let mut size = 256usize;
    loop {
        let mut pids = vec![0i32; size];
        // Returns how many pids it wrote (`proc_listchildpids` divides the bytes by the size of a pid).
        let n = unsafe { libc::proc_listchildpids(pid, pids.as_mut_ptr().cast(), (size * std::mem::size_of::<i32>()) as i32) };
        let Ok(n) = usize::try_from(n) else { return Vec::new() };
        if n < size || size >= MOST {
            pids.truncate(n.min(size));
            return pids.into_iter().filter(|p| *p > 0).collect();
        }
        size *= 4;
    }
}

/// `root` and all that descend from it.
fn tree(root: i32) -> Vec<i32> {
    let mut seen: HashSet<i32> = HashSet::from([root]);
    let mut order = vec![root];
    let mut at = 0;
    while let Some(&pid) = order.get(at) {
        at += 1;
        for child in children(pid) {
            if order.len() < MOST && seen.insert(child) {
                order.push(child);
            }
        }
    }
    order
}

fn name(pid: i32) -> String {
    let mut buf = [0u8; 64];
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    String::from_utf8_lossy(&buf[..usize::try_from(n).unwrap_or(0).min(buf.len())]).into_owned()
}

/// The listening sockets `pid` holds.
fn listening(pid: i32) -> Vec<(IpAddr, u16)> {
    let entry = std::mem::size_of::<libc::proc_fdinfo>();
    let need = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    let Ok(need) = usize::try_from(need).map(|n| n.max(entry)) else { return Vec::new() };
    let mut fds: Vec<libc::proc_fdinfo> = (0..need / entry + 8).map(|_| unsafe { std::mem::zeroed() }).collect();
    let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), (fds.len() * entry) as i32) };
    let Ok(got) = usize::try_from(got) else { return Vec::new() };
    fds.truncate(got / entry);
    let mut out = Vec::new();
    for fd in fds.iter().filter(|f| f.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32) {
        let mut buf = [0u8; BUFFER];
        let n = unsafe { libc::proc_pidfdinfo(pid, fd.proc_fd, PROC_PIDFDSOCKETINFO, buf.as_mut_ptr().cast(), BUFFER as i32) };
        if let Ok(n) = usize::try_from(n)
            && let Some(l) = listener(&buf[..n.min(BUFFER)])
        {
            out.push(l);
        }
    }
    out
}

/// The listening ports of each root's tree. A root of 0 (no pid) has none.
pub fn probe(roots: &[(String, u32)]) -> Vec<(String, Vec<Port>)> {
    roots
        .iter()
        .map(|(key, root)| {
            let Some(root) = i32::try_from(*root).ok().filter(|p| *p > 0) else { return (key.clone(), Vec::new()) };
            let found = tree(root).into_iter().flat_map(|pid| {
                let process = name(pid);
                listening(pid).into_iter().map(move |(addr, port)| (addr, port, process.clone()))
            });
            (key.clone(), merge(found))
        })
        .collect()
}
