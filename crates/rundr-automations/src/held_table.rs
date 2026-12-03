//! The transition table of the held machine, one block per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the state stays and nothing is asked. Written from what `step` does and read by hand.

pub const I: &str = "ignored";

pub const TABLE: &[(&str, &[&str])] = &[
    ("held", &[
        "Held(1,9)", // add
        "Editing(1)", // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        "Sending(1, \"first\") [Deliver(\"first\")]", // send
        I, // delivered
        I, // refused
        "Discarded(1) [Settled(1, discarded)]", // discard
        "Held(1) [Wake(87400)]", // tick-early
        "Held(1) [Wake(87400)]", // tick-late
    ]),
    ("held-two", &[
        "Held(1,2,9)", // add
        "Editing(1,2)", // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        "Sending(1,2, \"first second\") [Deliver(\"first second\")]", // send
        I, // delivered
        I, // refused
        "Discarded(1,2) [Settled(1,2, discarded)]", // discard
        "Held(1,2) [Wake(87400)]", // tick-early
        "Held(1,2) [Wake(87400)]", // tick-late
    ]),
    ("held-one-expiring", &[
        "Held(1,2,9)", // add
        "Editing(1,2)", // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        "Sending(1,2, \"first second\") [Deliver(\"first second\")]", // send
        I, // delivered
        I, // refused
        "Discarded(1,2) [Settled(1,2, discarded)]", // discard
        "Held(1,2) [Wake(1001)]", // tick-early
        "Held(2) [Settled(1, expired), Wake(87400)]", // tick-late
    ]),
    ("editing", &[
        "Editing(1 queued 9)", // add
        I, // edit
        "Sending(1, \"edited text\") [Deliver(\"edited text\")]", // edit-done
        "Held(1)", // edit-done-empty
        "Held(1)", // edit-cancel
        I, // send
        I, // delivered
        I, // refused
        I, // discard
        I, // tick-early
        I, // tick-late
    ]),
    ("sending", &[
        "Sending(1, \"first\" queued 3,9)", // add
        I, // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        I, // send
        "Sent(1 queued 3) [Settled(1, sent)]", // delivered
        "Failed(1,3: Claude Code is blocked (permission)) [Failed(1,3, Claude Code is blocked (permission))]", // refused
        I, // discard
        I, // tick-early
        I, // tick-late
    ]),
    ("sent", &[
        I, // add
        I, // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        I, // send
        I, // delivered
        I, // refused
        I, // discard
        I, // tick-early
        I, // tick-late
    ]),
    ("discarded", &[
        I, // add
        I, // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        I, // send
        I, // delivered
        I, // refused
        I, // discard
        I, // tick-early
        I, // tick-late
    ]),
    ("expired", &[
        I, // add
        I, // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        I, // send
        I, // delivered
        I, // refused
        I, // discard
        I, // tick-early
        I, // tick-late
    ]),
    ("failed", &[
        "Failed(1,9: Claude Code is blocked (permission))", // add
        "Editing(1)", // edit
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        "Sending(1, \"first\") [Deliver(\"first\")]", // send
        I, // delivered
        I, // refused
        "Discarded(1) [Settled(1, discarded)]", // discard
        "Failed(1: Claude Code is blocked (permission)) [Wake(87400)]", // tick-early
        "Failed(1: Claude Code is blocked (permission)) [Wake(87400)]", // tick-late
    ]),
];
