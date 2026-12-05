//! What a machine's state is called, once: the sidebar's head of a machine and the Machines list of Settings say the same word for the same state. The core's own words ("unreachable", "connecting",
//! "auth_failed", …) are for its logs and a tooltip; a person reads one of three.

/// A machine as a person sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Its spaces and terminals can be used.
    Connected,
    /// The core is reaching it, or it is reached and its spaces have not come yet.
    Connecting,
    /// The machine is asleep: it comes back when it wakes.
    Asleep,
    /// It refused the sign-in: it needs the person.
    SignInFailed,
    /// Anything else the core says: not reached now.
    NotConnected,
}

impl Reach {
    /// The core's `state` word for a machine as a person sees it; `spaces_ready` is whether its layout has come (a machine that is reached and has none yet is still connecting).
    pub fn of(state: &str, spaces_ready: bool) -> Reach {
        match state {
            "connected" if spaces_ready => Reach::Connected,
            "connected" | "connecting" => Reach::Connecting,
            "asleep" => Reach::Asleep,
            "auth_failed" => Reach::SignInFailed,
            _ => Reach::NotConnected,
        }
    }

    /// The word, as a title ("Not connected"); a place that wants it inside a sentence lowercases it.
    pub fn word(self) -> &'static str {
        match self {
            Reach::Connected => "Connected",
            Reach::Connecting => "Connecting\u{2026}",
            Reach::Asleep => "Asleep",
            Reach::SignInFailed => "Sign-in failed",
            Reach::NotConnected => "Not connected",
        }
    }

    /// Whether the person has something to do for it: the word is in the danger ink.
    pub fn needs_you(self) -> bool {
        self == Reach::SignInFailed
    }
}

#[cfg(test)]
mod tests {
    use super::Reach;

    #[test]
    fn every_state_the_core_says_has_one_word_and_a_sign_in_failure_is_its_own() {
        let words = |ready| ["connected", "asleep", "unreachable", "connecting", "auth_failed", ""].into_iter().map(|s| Reach::of(s, ready).word()).collect::<Vec<_>>();
        assert_eq!(words(true), ["Connected", "Asleep", "Not connected", "Connecting\u{2026}", "Sign-in failed", "Not connected"]);
        // A machine that is reached but has no spaces yet is connecting, not connected with none.
        assert_eq!(words(false)[0], "Connecting\u{2026}");
        assert!(Reach::of("auth_failed", true).needs_you() && !Reach::of("unreachable", true).needs_you());
    }
}
