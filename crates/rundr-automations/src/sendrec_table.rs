//! The transition table of the send record's machine, one block per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the state stays and nothing is asked. Written from what `step` does and read by hand.

pub const I: &str = "ignored";

pub const TABLE: &[(&str, &[&str])] = &[
    ("queued", &[
        "Working(5)", // delivered-started
        "NotStarted", // delivered-not-started
        "Unknown", // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        "Gone", // ended
        I, // cannot
        I, // again
    ]),
    ("sent", &[
        "Working(5)", // delivered-started
        "NotStarted", // delivered-not-started
        "Unknown", // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        "Gone", // ended
        "Unknown", // cannot
        "Superseded", // again
    ]),
    ("working", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        "Answered(idle) [Answered]", // turn-ended-idle
        "Answered(done) [Answered]", // turn-ended-done
        "Answered(error) [Answered]", // turn-ended-error
        "NeedsYou(6) [NeedsYou]", // turn-ended-blocked
        "Answered(ended) [Answered]", // turn-ended-working-again
        "Answered(ended) [Answered]", // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        "Unknown", // same-turn-idle-late
        "NeedsYou(5) [NeedsYou]", // same-turn-blocked
        "Unknown", // earlier-turn
        "Gone", // ended
        "Unknown", // cannot
        "Superseded", // again
    ]),
    ("needs-you", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        "Answered(idle) [Answered]", // turn-ended-idle
        "Answered(done) [Answered]", // turn-ended-done
        "Answered(error) [Answered]", // turn-ended-error
        "NeedsYou(6) [NeedsYou]", // turn-ended-blocked
        "Answered(ended) [Answered]", // turn-ended-working-again
        "Answered(ended) [Answered]", // turn-ended-no-word
        "Working(5)", // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        "Unknown", // earlier-turn
        "Gone", // ended
        "Unknown", // cannot
        "Superseded", // again
    ]),
    ("answered", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        I, // ended
        I, // cannot
        I, // again
    ]),
    ("not-started", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        "Gone", // ended
        I, // cannot
        "Superseded", // again
    ]),
    ("gone", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        I, // ended
        I, // cannot
        I, // again
    ]),
    ("superseded", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        I, // ended
        I, // cannot
        I, // again
    ]),
    ("unknown", &[
        I, // delivered-started
        I, // delivered-not-started
        I, // delivered-unreported
        I, // turn-ended-idle
        I, // turn-ended-done
        I, // turn-ended-error
        I, // turn-ended-blocked
        I, // turn-ended-working-again
        I, // turn-ended-no-word
        I, // same-turn-working
        I, // same-turn-idle-early
        I, // same-turn-idle-late
        I, // same-turn-blocked
        I, // earlier-turn
        "Gone", // ended
        I, // cannot
        I, // again
    ]),
];
