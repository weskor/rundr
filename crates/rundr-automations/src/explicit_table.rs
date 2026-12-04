//! The transition table of the explicit machine, one block per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the state stays and nothing is asked. Written from what `step` does and read by hand.

pub const I: &str = "ignored";

/// The columns: start-reported, start-silent, start-not-an-agent, start-away, answer-copy, answer-anyway, answer-cancel, sent, sent-blocked, sent-gone, dismiss, tick-early, tick-waiting, tick-late, give-up.
/// Sending and Waiting began at second 10 (a wake is for second 12, the end of the wait for second 85).
pub const TABLE: &[(&str, &[&str])] = &[
    ("idle", &[
        "Sending [Send(t1, 49 chars), Wake(12.0)]", // start-reported
        "Confirming(Claude Code has not reported a status) [Ask(Claude Code has not reported a status, copy+anyway)]", // start-silent
        "Confirming(zsh is not a known agent) [Ask(zsh is not a known agent, copy+anyway)]", // start-not-an-agent
        "Idle [Failed(not available on vps: it is unreachable)]", // start-away
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
        I, // sent
        I, // sent-blocked
        I, // sent-gone
        I, // dismiss
        I, // tick-early
        I, // tick-waiting
        I, // tick-late
        I, // give-up
    ]),
    ("confirming", &[
        I, // start-reported
        I, // start-silent
        I, // start-not-an-agent
        I, // start-away
        "Idle [Copy]", // answer-copy
        "Sending [Send(t1, 49 chars), Wake(12.0)]", // answer-anyway
        "Idle [Cancelled]", // answer-cancel
        I, // sent
        I, // sent-blocked
        I, // sent-gone
        "Idle [Cancelled]", // dismiss
        I, // tick-early
        I, // tick-waiting
        I, // tick-late
        I, // give-up
    ]),
    ("sending", &[
        I, // start-reported
        I, // start-silent
        I, // start-not-an-agent
        I, // start-away
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
        "Idle [Done(turn 4)]", // sent
        "Refused(Claude Code is asking for permission) [Ask(Claude Code is asking for permission, copy)]", // sent-blocked
        "Idle [Failed(the terminal t1 has finished)]", // sent-gone
        I, // dismiss
        I, // tick-early
        "Waiting [Wake(85.0)]", // tick-waiting
        "Unsure [Unsure(too long)]", // tick-late
        I, // give-up
    ]),
    ("waiting", &[
        I, // start-reported
        I, // start-silent
        I, // start-not-an-agent
        I, // start-away
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
        "Idle [Done(turn 4)]", // sent
        "Refused(Claude Code is asking for permission) [Ask(Claude Code is asking for permission, copy)]", // sent-blocked
        "Idle [Failed(the terminal t1 has finished)]", // sent-gone
        I, // dismiss
        I, // tick-early
        I, // tick-waiting
        "Unsure [Unsure(too long)]", // tick-late
        "Unsure [Unsure(gave up)]", // give-up
    ]),
    ("unsure", &[
        I, // start-reported
        I, // start-silent
        I, // start-not-an-agent
        I, // start-away
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
        "Idle [Done(turn 4)]", // sent
        "Refused(Claude Code is asking for permission) [Ask(Claude Code is asking for permission, copy)]", // sent-blocked
        "Idle [Failed(the terminal t1 has finished)]", // sent-gone
        I, // dismiss
        I, // tick-early
        I, // tick-waiting
        I, // tick-late
        I, // give-up
    ]),
    ("refused", &[
        I, // start-reported
        I, // start-silent
        I, // start-not-an-agent
        I, // start-away
        "Idle [Copy]", // answer-copy
        I, // answer-anyway
        "Idle [Cancelled]", // answer-cancel
        I, // sent
        I, // sent-blocked
        I, // sent-gone
        "Idle [Cancelled]", // dismiss
        I, // tick-early
        I, // tick-waiting
        I, // tick-late
        I, // give-up
    ]),
];
