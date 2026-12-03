//! The transition table of the explicit machine, one block per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the state stays and nothing is asked. Written from what `step` does and read by hand.

pub const I: &str = "ignored";

pub const TABLE: &[(&str, &[&str])] = &[
    ("idle", &[
        "Sending [Send(t1, 49 chars)]", // start-reported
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
    ]),
    ("confirming", &[
        I, // start-reported
        I, // start-silent
        I, // start-not-an-agent
        I, // start-away
        "Idle [Copy]", // answer-copy
        "Sending [Send(t1, 49 chars)]", // answer-anyway
        "Idle [Cancelled]", // answer-cancel
        I, // sent
        I, // sent-blocked
        I, // sent-gone
        "Idle [Cancelled]", // dismiss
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
    ]),
];
