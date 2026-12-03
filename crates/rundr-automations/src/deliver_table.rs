//! The transition table of the deliver machine, one block per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the state stays and nothing is asked. Written from what `step` does and read by hand.

pub const I: &str = "ignored";

pub const TABLE: &[(&str, &[&str])] = &[
    ("open", &[
        "Holding(7)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        I, // withdraw
        I, // hurry
        I, // leave
    ]),
    ("open-told-30s-ago", &[
        "Holding(7 told@970)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("holding", &[
        "Holding(1,7)", // offer
        "Checking(1; rest 0) [Read(t1)]", // look
        "Holding(1: Claude Code is asking a question) [Waiting(1, Claude Code is asking a question)]", // look-blocked
        "Checking(1; rest 0, done) [Read(t1)]", // look-done
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-no-agent
        "Checking(1; rest 0) [Read(t1)]", // look-capped
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-booted
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-booted-done
        "Checking(1; rest 0) [Read(t1)]", // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("holding-told-30s-ago", &[
        "Holding(1,7: sent less than a minute ago told@970)", // offer
        "Holding(1: sent less than a minute ago told@970) [Wake(1030)]", // look
        "Holding(1: Claude Code is asking a question told@970) [Waiting(1, Claude Code is asking a question)]", // look-blocked
        "Holding(1: sent less than a minute ago told@970) [Wake(1030)]", // look-done
        "Holding(1: no agent terminal in this workspace told@970) [Waiting(1, no agent terminal in this workspace)]", // look-no-agent
        "Holding(1: sent less than a minute ago told@970) [Wake(1030)]", // look-capped
        "Holding(1: no agent terminal in this workspace told@970) [Waiting(1, no agent terminal in this workspace)]", // look-booted
        "Holding(1: no agent terminal in this workspace told@970) [Waiting(1, no agent terminal in this workspace)]", // look-booted-done
        "Checking(1; rest 0 told@970) [Read(t1)]", // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open told@970", // withdraw
        "Holding(1: sent less than a minute ago)", // hurry
        "Open", // leave
    ]),
    ("holding-refused", &[
        "Holding(1,7: Claude Code is asking you to confirm retry@1005)", // offer
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-blocked
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-done
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-no-agent
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-capped
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-booted
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-booted-done
        "Checking(1; rest 0) [Read(t1)]", // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open retry@1005", // withdraw
        "Holding(1: Claude Code is asking you to confirm)", // hurry
        "Open", // leave
    ]),
    ("holding-hold-mode", &[
        "Holding(1,7)", // offer
        "Open [Hold(1, t1, \"message 1\"), Accepted(1, Held for you)]", // look
        "Open [Hold(1, t1, \"message 1\"), Accepted(1, Held for you)]", // look-blocked
        "Open [Hold(1, t1, \"message 1\"), Accepted(1, Held for you)]", // look-done
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-no-agent
        "Open [Hold(1, t1, \"message 1\"), Accepted(1, Held for you)]", // look-capped
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-booted
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-booted-done
        "Open [Hold(1, t1, \"message 1\"), Accepted(1, Held for you)]", // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("holding-fresh", &[
        "Holding(1,7)", // offer
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look-blocked
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look-done
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look-no-agent
        "Open [Skipped(1, 3 agents started by automations are still open in this workspace (the limit is 3): close one, or raise the limit in Settings)]", // look-capped
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look-booted
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look-booted-done
        "Spawning(1, rest 0) [Spawn(1, claude, \"message 1\")]", // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("holding-fresh-hold-mode", &[
        "Holding(1,7)", // offer
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look-blocked
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look-done
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look-no-agent
        "Open [Skipped(1, 3 agents started by automations are still open in this workspace (the limit is 3): close one, or raise the limit in Settings)]", // look-capped
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look-booted
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look-booted-done
        "Spawning(1, rest 0) [Spawn(1, claude)]", // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("checking", &[
        "Checking(1; rest 2)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        "Holding(1,2: could not read Claude Code's screen: it did not answer retry@1105) [Waiting(1, could not read Claude Code's screen: it did not answer), Waiting(2, could not read Claude Code's screen: it did not answer), Wake(1105)]", // look-late
        "Sending(1; rest 1) [Send(t1, \"message 1\", [1])]", // screen-idle
        "Holding(1,2: Claude Code is asking you to choose retry@1005) [Waiting(1, Claude Code is asking you to choose), Waiting(2, Claude Code is asking you to choose), Wake(1005)]", // screen-asks
        "Holding(1,2: could not read Claude Code's screen: the terminal went away retry@1005) [Waiting(1, could not read Claude Code's screen: the terminal went away), Waiting(2, could not read Claude Code's screen: the terminal went away), Wake(1005)]", // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Holding(2)", // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("checking-done", &[
        "Checking(1; rest 2, done)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        "Holding(1,2: could not read Claude Code's screen: it did not answer retry@1105) [Waiting(1, could not read Claude Code's screen: it did not answer), Waiting(2, could not read Claude Code's screen: it did not answer), Wake(1105)]", // look-late
        "Sending(1; rest 1, done) [Send(t1, \"message 1\", [1], without if)]", // screen-idle
        "Holding(1,2: Claude Code is asking you to choose retry@1005) [Waiting(1, Claude Code is asking you to choose), Waiting(2, Claude Code is asking you to choose), Wake(1005)]", // screen-asks
        "Holding(1,2: could not read Claude Code's screen: the terminal went away retry@1005) [Waiting(1, could not read Claude Code's screen: the terminal went away), Waiting(2, could not read Claude Code's screen: the terminal went away), Wake(1005)]", // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Holding(2)", // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("sending", &[
        "Sending(1; rest 2)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        "Holding(2: sent less than a minute ago told@1000) [Accepted(1, Sent; the agent started working, turn 3), Wake(1060)]", // sent
        "Holding(2: sent less than a minute ago told@1000) [Accepted(1, Sent; the agent started working, turn 3), Wake(1060)]", // sent-on-done
        "Holding(2: sent less than a minute ago told@1000) [Accepted(1, Sent; the agent started working, turn 3), Wake(1060)]", // sent-on-working
        "Holding(1,2: Claude Code is asking a question retry@1005) [Waiting(1, Claude Code is asking a question), Waiting(2, Claude Code is asking a question), Wake(1005)]", // sent-refused
        "Holding(1,2: no reply from core retry@1030) [Waiting(1, no reply from core), Waiting(2, no reply from core), Wake(1030)]", // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("sending-done", &[
        "Sending(1; rest 2, done)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        "Holding(2: sent less than a minute ago told@1000) [Accepted(1, Sent; the agent started working, turn 3), Wake(1060)]", // sent
        "Holding(2: sent less than a minute ago told@1000) [Accepted(1, Sent; the agent started working, turn 3), Wake(1060)]", // sent-on-done
        "Holding(2: sent less than a minute ago told@1000) [Accepted(1, Sent into a changed state: Claude Code was done when rundr looked, and working when the text went in. It is not sent again, turn 3), Wake(1060)]", // sent-on-working
        "Holding(1,2: Claude Code is asking a question retry@1005) [Waiting(1, Claude Code is asking a question), Waiting(2, Claude Code is asking a question), Wake(1005)]", // sent-refused
        "Holding(1,2: no reply from core retry@1030) [Waiting(1, no reply from core), Waiting(2, no reply from core), Wake(1030)]", // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("spawning", &[
        "Spawning(1, rest 1)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        "Open told@1000 [Accepted(1, Started claude; its first message went in, turn 3)]", // started-sent
        "Following(1, t9, rest 0 told@1000) [Wake(1000)]", // started-no-template
        "Following(1, t9, rest 0 told@1000) [Wake(1000)]", // started-not-sent
        "Holding(1: could not start claude: no such program retry@1030) [Waiting(1, could not start claude: no such program), Wake(1030)]", // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("spawning-hold-mode", &[
        "Spawning(1, rest 1)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        I, // look-booted
        I, // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        "Open told@1000 [Hold(1, t9, \"message 1\"), Accepted(1, Started claude)]", // started-sent
        "Open told@1000 [Hold(1, t9, \"message 1\"), Accepted(1, Started claude)]", // started-no-template
        "Open told@1000 [Hold(1, t9, \"message 1\"), Accepted(1, Started claude)]", // started-not-sent
        "Holding(1: could not start claude: no such program retry@1030) [Waiting(1, could not start claude: no such program), Wake(1030)]", // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
    ]),
    ("following", &[
        "Following(1, t9, rest 1)", // offer
        I, // look
        I, // look-blocked
        I, // look-done
        I, // look-no-agent
        I, // look-capped
        "Checking(1; rest 0) [Read(t9)]", // look-booted
        "Checking(1; rest 0, done) [Read(t9)]", // look-booted-done
        I, // look-late
        I, // screen-idle
        I, // screen-asks
        I, // screen-failed
        I, // sent
        I, // sent-on-done
        I, // sent-on-working
        I, // sent-refused
        I, // sent-failed
        I, // started-sent
        I, // started-no-template
        I, // started-not-sent
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
    ]),
];
