//! What a machine's state is called, once: the sidebar's head of a machine and the Machines list of Settings say the same word for the same state. The core's own words ("unreachable", "connecting",
//! "auth_failed", …) are for its logs and a tooltip; a person reads one of three.

/// A machine as a person sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Its spaces and terminals can be used.
    Connected,
    /// The machine is asleep: it comes back when it wakes.
    Asleep,
    /// Anything else the core says: not reached now.
    NotConnected,
}

impl Reach {
    /// The core's `state` word for a machine as a person sees it.
    pub fn of(state: &str) -> Reach {
        match state {
            "connected" => Reach::Connected,
            "asleep" => Reach::Asleep,
            _ => Reach::NotConnected,
        }
    }

    /// The word, as a title ("Not connected"); a place that wants it inside a sentence lowercases it.
    pub fn word(self) -> &'static str {
        match self {
            Reach::Connected => "Connected",
            Reach::Asleep => "Asleep",
            Reach::NotConnected => "Not connected",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Reach;

    #[test]
    fn every_state_the_core_says_has_one_word() {
        let words: Vec<_> = ["connected", "asleep", "unreachable", "connecting", "auth_failed", ""].into_iter().map(|s| Reach::of(s).word()).collect();
        assert_eq!(words, ["Connected", "Asleep", "Not connected", "Not connected", "Not connected", "Not connected"]);
    }
}
