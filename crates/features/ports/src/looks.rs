//! What the window shows of the ports found: a port shows once it has been listening for two looks in a row, and goes the moment a look does not find it.
//!
//! A short-lived server, a test that binds a port for a second, a program's ephemeral listener: each is gone before its second look, so none of them flashes in a header. The rule is
//! the whole of this file; the looks are `poll`'s and the finding is `rundr_shell::ports`'s.

use rundr_shell::ports::Port;
use std::collections::{BTreeMap, HashMap};

/// What was found for one terminal at the last look.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    /// Found at this look and the one before: shown.
    steady: Vec<Port>,
    /// Found at this look only.
    fresh: Vec<Port>,
}

/// The ports of the terminals that were looked at, by address.
#[derive(Clone, Debug, Default)]
pub struct Looks {
    seen: HashMap<String, Seen>,
}

impl Looks {
    /// The ports shown for the terminal at `address`, by port.
    pub fn shown(&self, address: &str) -> &[Port] {
        self.seen.get(address).map_or(&[], |s| &s.steady)
    }

    /// A look found `found` (an entry for each terminal looked at). A terminal that was not looked at is forgotten: what it listened on when it was last seen is not its ports now.
    /// Whether what is shown changed.
    pub fn note(&mut self, found: Vec<(String, Vec<Port>)>) -> bool {
        let mut next = HashMap::new();
        for (address, ports) in found {
            let before = self.seen.get(&address);
            let mut seen = Seen::default();
            for port in ports {
                let known = before.is_some_and(|b| b.steady.iter().chain(&b.fresh).any(|p| p.port == port.port));
                if known { seen.steady.push(port) } else { seen.fresh.push(port) }
            }
            next.insert(address, seen);
        }
        let shown = |m: &HashMap<String, Seen>| m.iter().filter(|(_, s)| !s.steady.is_empty()).map(|(a, s)| (a.clone(), s.steady.clone())).collect::<BTreeMap<_, _>>();
        let changed = shown(&self.seen) != shown(&next);
        self.seen = next;
        changed
    }

    /// Shows `ports` for `address` at once (a scene's).
    pub fn pin(&mut self, address: &str, ports: Vec<Port>) {
        self.seen.insert(address.to_owned(), Seen { steady: ports, fresh: Vec::new() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(n: u16) -> Port {
        Port { port: n, host: "localhost".into(), process: "node".into() }
    }

    fn look(looks: &mut Looks, address: &str, ports: &[u16]) -> (bool, Vec<u16>) {
        let changed = looks.note(vec![(address.to_owned(), ports.iter().map(|p| port(*p)).collect())]);
        (changed, looks.shown(address).iter().map(|p| p.port).collect())
    }

    #[test]
    fn a_port_shows_at_its_second_look_in_a_row_and_goes_at_the_first_that_misses_it() {
        let mut b = Looks::default();
        assert_eq!(look(&mut b, "t1", &[5173]), (false, vec![]), "one look is not a server");
        assert_eq!(look(&mut b, "t1", &[5173]), (true, vec![5173]));
        assert_eq!(look(&mut b, "t1", &[5173]), (false, vec![5173]), "nothing moved: no redraw");
        assert_eq!(look(&mut b, "t1", &[]), (true, vec![]), "gone at once");
        assert_eq!(look(&mut b, "t1", &[5173]), (false, vec![]), "and it has to earn its place again");
    }

    #[test]
    fn a_port_that_comes_and_goes_between_looks_never_shows() {
        let mut b = Looks::default();
        for ports in [&[9000][..], &[], &[9000], &[], &[9000]] {
            assert!(look(&mut b, "t1", ports).1.is_empty());
        }
    }

    #[test]
    fn each_port_and_each_terminal_has_its_own_two_looks() {
        let mut b = Looks::default();
        look(&mut b, "t1", &[5173]);
        assert_eq!(look(&mut b, "t1", &[5173, 9229]).1, vec![5173], "the second port is new");
        assert_eq!(look(&mut b, "t1", &[5173, 9229]).1, vec![5173, 9229]);
        assert_eq!(look(&mut b, "t2", &[5173]).1, Vec::<u16>::new(), "t1 listening on it says nothing of t2");
    }

    /// Harm: a terminal that is no longer looked at (another workspace) keeps no ports: they would be a stale answer.
    #[test]
    fn a_terminal_that_was_not_looked_at_shows_nothing() {
        let mut b = Looks::default();
        look(&mut b, "t1", &[5173]);
        assert_eq!(look(&mut b, "t1", &[5173]).1, vec![5173]);
        assert!(b.note(vec![("t2".to_owned(), vec![])]), "t1's chip goes");
        assert!(b.shown("t1").is_empty());
    }
}
