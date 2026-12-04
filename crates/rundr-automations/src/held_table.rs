//! The transition table of the held machine, one block per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the state stays and nothing is asked. Written from what `step` does and read by hand.
//!
//! The person's own queue is in the same table: `queued-two` (their messages wait for the agent), `queued-behind-automation` (an automation's message that waits for them does not hold their messages up), `checking` (the
//! screen of an agent found at rest is being looked at), `editing-one` (one queued message is in the dialog) and `sending-queued` (the queue's own delivery: a refusal puts the message back, nothing is typed).

pub const I: &str = "ignored";

pub const TABLE: &[(&str, &[&str])] = &[
    ("held", &[
        "Held(1,9)", // add
        "Editing(1)", // edit
        I, // edit-one
        "Sending(1, \"first\") [Deliver(\"first\")]", // send-one
        "Discarded(1) [Settled(1, discarded)]", // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
        "Editing(only 2 of 1,2)", // edit-one
        "Sending(1, \"first\" queued 2) [Deliver(\"first\")]", // send-one
        "Held(2) [Settled(1, discarded)]", // remove
        "Held(2,1)", // move-down
        "Held(2,1)", // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
        "Editing(only 2 of 1,2)", // edit-one
        "Sending(1, \"first\" queued 2) [Deliver(\"first\")]", // send-one
        "Held(2) [Settled(1, discarded)]", // remove
        "Held(2,1)", // move-down
        "Held(2,1)", // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
    ("queued-two", &[
        "Held(1,2,9)", // add
        I, // edit
        "Editing(only 2 of 1,2)", // edit-one
        "Sending(1, \"first\" queued 2) [Deliver(\"first\")]", // send-one
        "Held(2) [Settled(1, discarded)]", // remove
        "Held(2,1)", // move-down
        "Held(2,1)", // move-up
        "Checking(1,2 for 1 at Idle) [Read]", // rest-idle
        "Checking(1,2 for 1 at Done) [Read]", // rest-done
        I, // screen-clear
        I, // screen-asks
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        I, // send
        I, // delivered
        I, // refused
        I, // discard
        "Held(1,2) [Wake(87400)]", // tick-early
        "Held(1,2) [Wake(87400)]", // tick-late
    ]),
    ("queued-behind-automation", &[
        "Held(1,2,9)", // add
        "Editing(1 queued 2)", // edit
        "Editing(only 2 of 1,2)", // edit-one
        "Sending(1, \"check failed\" queued 2) [Deliver(\"check failed\")]", // send-one
        "Held(2) [Settled(1, discarded)]", // remove
        "Held(2,1)", // move-down
        "Held(2,1)", // move-up
        "Checking(1,2 for 2 at Idle) [Read]", // rest-idle
        "Checking(1,2 for 2 at Done) [Read]", // rest-done
        I, // screen-clear
        I, // screen-asks
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        "Sending(1, \"check failed\" queued 2) [Deliver(\"check failed\")]", // send
        I, // delivered
        I, // refused
        "Held(2) [Settled(1, discarded)]", // discard
        "Held(1,2) [Wake(87400)]", // tick-early
        "Held(1,2) [Wake(87400)]", // tick-late
    ]),
    ("checking", &[
        "Checking(1,2,9 for 1 at Idle)", // add
        I, // edit
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        "Sending(1, \"first\" queued 2 at Idle) [Deliver(\"first\" at Idle)]", // screen-clear
        "Held(1,2)", // screen-asks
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
    ("editing", &[
        "Editing(1 queued 9)", // add
        I, // edit
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
    ("editing-one", &[
        "Editing(only 2 of 1,2 queued 9)", // add
        I, // edit
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
        "Held(1,2)", // edit-done
        "Held(1,2)", // edit-done-empty
        "Held(1,2)", // edit-cancel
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
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
    ("sending-queued", &[
        "Sending(1, \"first\" queued 2,9 at Idle)", // add
        I, // edit
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
        I, // edit-done
        I, // edit-done-empty
        I, // edit-cancel
        I, // send
        "Sent(1 queued 2) [Settled(1, sent)]", // delivered
        "Held(1,2)", // refused
        I, // discard
        I, // tick-early
        I, // tick-late
    ]),
    ("sent", &[
        I, // add
        I, // edit
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
        I, // edit-one
        I, // send-one
        I, // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
        "Held(1)", // edit-one
        "Sending(1, \"first\") [Deliver(\"first\")]", // send-one
        "Discarded(1) [Settled(1, discarded)]", // remove
        I, // move-down
        I, // move-up
        I, // rest-idle
        I, // rest-done
        I, // screen-clear
        I, // screen-asks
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
