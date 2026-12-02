//! The transition table of the delivery machine, one line per state and one outcome per event in the order `every_state_meets_every_event` lists them (the comment says which). `ignored`: the
//! state stays and nothing is asked. `Holding(1,7: why retry@1005)`: offers 1 and 7 wait for `why`, nothing is read before second 1005; `told@970`: a message was typed at second 970 of a clock
//! of 1000.

pub const I: &str = "ignored";

pub const TABLE: &[(&str, &[&str])] = &[
    ("open", &[
        "Holding(7)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Open typed", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        I, // withdraw
        I, // hurry
        I, // leave
        "Holding(8)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("open-told-30s-ago", &[
        "Holding(7 told@970)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Open told@970 typed", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
        "Holding(8 told@970)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("holding", &[
        "Holding(1,7)", // offer
        "Checking(1; rest 0, reading) [Read(t1)]", // look
        "Holding(1: Claude Code is asking a question) [Waiting(1, Claude Code is asking a question)]", // look-asking
        "Holding(1: no agent terminal in this workspace) [Waiting(1, no agent terminal in this workspace)]", // look-no-agent
        "Checking(1; rest 0, reading) [Read(t1)]", // look-ready
        "Checking(1; rest 0, reading) [Read(t1)]", // look-capped
        "Checking(1; rest 0, reading) [Read(t1)]", // look-settled
        "Checking(1; rest 0, reading) [Read(t1)]", // look-late
        "Holding(1 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Holding(1,8)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("holding-told-30s-ago", &[
        "Holding(1,7: told less than a minute ago told@970)", // offer
        "Holding(1: told less than a minute ago told@970) [Wake(1030)]", // look
        "Holding(1: Claude Code is asking a question told@970) [Waiting(1, Claude Code is asking a question)]", // look-asking
        "Holding(1: no agent terminal in this workspace told@970) [Waiting(1, no agent terminal in this workspace)]", // look-no-agent
        "Holding(1: told less than a minute ago told@970) [Wake(1030)]", // look-ready
        "Holding(1: told less than a minute ago told@970) [Wake(1030)]", // look-capped
        "Holding(1: told less than a minute ago told@970) [Wake(1030)]", // look-settled
        "Checking(1; rest 0, reading told@970) [Read(t1)]", // look-late
        "Holding(1: told less than a minute ago told@970 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open told@970", // withdraw
        "Holding(1: told less than a minute ago)", // hurry
        "Open", // leave
        "Holding(1,8: told less than a minute ago told@970)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("holding-screen-said-no", &[
        "Holding(1,7: Claude Code is asking you to confirm retry@1005)", // offer
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-asking
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-no-agent
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-ready
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-capped
        "Holding(1: Claude Code is asking you to confirm retry@1005) [Wake(1005)]", // look-settled
        "Checking(1; rest 0, reading) [Read(t1)]", // look-late
        "Holding(1: Claude Code is asking you to confirm typed retry@1005)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open retry@1005", // withdraw
        "Holding(1: Claude Code is asking you to confirm)", // hurry
        "Open", // leave
        "Holding(1,8: Claude Code is asking you to confirm retry@1005)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("holding-fresh", &[
        "Holding(1,7)", // offer
        "Starting(1, spawning, rest 0) [Spawn(1, claude)]", // look
        "Starting(1, spawning, rest 0) [Spawn(1, claude)]", // look-asking
        "Starting(1, spawning, rest 0) [Spawn(1, claude)]", // look-no-agent
        "Starting(1, spawning, rest 0) [Spawn(1, claude)]", // look-ready
        "Open [Skipped(1, 3 agents started by automations are still open in this workspace (the limit is 3): close one, or raise the limit in Settings)]", // look-capped
        "Starting(1, spawning, rest 0) [Spawn(1, claude)]", // look-settled
        "Starting(1, spawning, rest 0) [Spawn(1, claude)]", // look-late
        "Holding(1 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Holding(1,8)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("checking-reading", &[
        "Checking(1; rest 2, reading)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        "Holding(1,2: could not read Claude Code's screen: it did not answer retry@1105) [Waiting(1, could not read Claude Code's screen: it did not answer), Waiting(2, could not read Claude Code's screen: it did not answer), Wake(1105)]", // look-late
        "Holding(1,2: you typed in the agent's terminal a moment ago typed) [Waiting(1, you typed in the agent's terminal a moment ago), Waiting(2, you typed in the agent's terminal a moment ago)]", // person-typed
        "Checking(1; rest 1, settling until 1000) [Wake(1000)]", // screen-empty-line
        "Holding(1,2: there is text on Claude Code's input line already retry@1005) [Waiting(1, there is text on Claude Code's input line already), Waiting(2, there is text on Claude Code's input line already), Wake(1005)]", // screen-draft
        "Holding(1,2: Claude Code is asking you to choose retry@1005) [Waiting(1, Claude Code is asking you to choose), Waiting(2, Claude Code is asking you to choose), Wake(1005)]", // screen-asks
        "Checking(1; rest 1, settling until 1000) [Wake(1000)]", // screen-changed
        "Holding(1,2: there is text on Claude Code's input line already retry@1005) [Waiting(1, there is text on Claude Code's input line already), Waiting(2, there is text on Claude Code's input line already), Wake(1005)]", // screen-text-landed
        "Holding(1,2: could not read Claude Code's screen: the terminal went away retry@1005) [Waiting(1, could not read Claude Code's screen: the terminal went away), Waiting(2, could not read Claude Code's screen: the terminal went away), Wake(1005)]", // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Holding(2)", // withdraw
        I, // hurry
        "Open", // leave
        "Checking(1; rest 2, reading)", // offer-explicit
        "Holding(1,2: rundr cannot see Claude Code's input line retry@1005) [Waiting(1, rundr cannot see Claude Code's input line), Waiting(2, rundr cannot see Claude Code's input line), Wake(1005)]", // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("checking-settling", &[
        "Checking(1; rest 1, settling until 1000)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        "Checking(1; rest 0, rereading) [Read(t1)]", // look-settled
        "Checking(1; rest 0, rereading) [Read(t1)]", // look-late
        "Holding(1: you typed in the agent's terminal a moment ago typed) [Waiting(1, you typed in the agent's terminal a moment ago)]", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Checking(1; rest 1, settling until 1000)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("checking-rereading", &[
        "Checking(1; rest 1, rereading)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        "Holding(1: could not read Claude Code's screen: it did not answer retry@1105) [Waiting(1, could not read Claude Code's screen: it did not answer), Wake(1105)]", // look-late
        "Holding(1: you typed in the agent's terminal a moment ago typed) [Waiting(1, you typed in the agent's terminal a moment ago)]", // person-typed
        "Typing(1; rest 0) [Type(t1, \"message 1\", [1])]", // screen-empty-line
        "Holding(1: there is text on Claude Code's input line already retry@1005) [Waiting(1, there is text on Claude Code's input line already), Wake(1005)]", // screen-draft
        "Holding(1: Claude Code is asking you to choose retry@1005) [Waiting(1, Claude Code is asking you to choose), Wake(1005)]", // screen-asks
        "Holding(1: Claude Code's screen is still changing retry@1005) [Waiting(1, Claude Code's screen is still changing), Wake(1005)]", // screen-changed
        "Holding(1: there is text on Claude Code's input line already retry@1005) [Waiting(1, there is text on Claude Code's input line already), Wake(1005)]", // screen-text-landed
        "Holding(1: could not read Claude Code's screen: the terminal went away retry@1005) [Waiting(1, could not read Claude Code's screen: the terminal went away), Wake(1005)]", // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Checking(1; rest 1, rereading)", // offer-explicit
        "Holding(1: rundr cannot see Claude Code's input line retry@1005) [Waiting(1, rundr cannot see Claude Code's input line), Wake(1005)]", // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("typing", &[
        "Typing(1; rest 2)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Typing(1; rest 1 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, waiting for you), Wake(1060)]", // sent
        "Holding(1,2: could not type: gone retry@1030) [Waiting(1, could not type: gone), Wake(1030)]", // sent-failed
        I, // started
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
        "Typing(1; rest 2)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("typing-enter", &[
        "Typing(1; rest 1)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Typing(1; rest 0 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        "Confirming(1; rest 0) [Read(t1)]", // sent
        "Holding(1: could not type: gone retry@1030) [Waiting(1, could not type: gone), Wake(1030)]", // sent-failed
        I, // started
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
        "Typing(1; rest 1)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("confirming", &[
        "Confirming(1; rest 2)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        "Holding(2: told less than a minute ago told@1100) [Accepted(1, Typed, not sent: could not confirm (its screen did not answer)), Wake(1160)]", // look-late
        "Holding(2: told less than a minute ago told@1000 typed) [Accepted(1, Typed, not sent: you typed in the terminal meanwhile), Wake(1060)]", // person-typed
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, not sent: could not confirm that the text is on the input line), Wake(1060)]", // screen-empty-line
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, not sent: could not confirm that the text is on the input line), Wake(1060)]", // screen-draft
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, not sent: Claude Code is asking you to choose), Wake(1060)]", // screen-asks
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, not sent: could not confirm that the text is on the input line), Wake(1060)]", // screen-changed
        "Pressing(1; rest 1) [Press(t1, [1])]", // screen-text-landed
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, not sent: could not confirm (the terminal went away)), Wake(1060)]", // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
        "Confirming(1; rest 2)", // offer-explicit
        "Holding(2: told less than a minute ago told@1000) [Accepted(1, Typed, not sent: rundr cannot see Claude Code's input line), Wake(1060)]", // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("pressing", &[
        "Pressing(1; rest 1)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Pressing(1; rest 0 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        "Open told@1000 [Accepted(1, Typed and sent, pressed)]", // sent
        "Open told@1000 [Accepted(1, Typed, not sent: could not press Enter (gone))]", // sent-failed
        I, // started
        I, // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
        "Pressing(1; rest 1)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("starting-spawning", &[
        "Starting(1, spawning, rest 1)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        I, // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        "Starting(1, t9, rest 0) [Wake(1090)]", // started
        "Holding(1: could not start claude: no such program retry@1030) [Waiting(1, could not start claude: no such program), Wake(1030)]", // started-failed
        I, // withdraw
        I, // hurry
        "Open", // leave
        "Starting(1, spawning, rest 1)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("starting-booted", &[
        "Starting(1, t9, rest 1)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        "Checking(1; rest 0, reading) [Read(t9)]", // look-ready
        I, // look-capped
        I, // look-settled
        "Open [GaveUp(1, claude did not report itself as an agent within 90 seconds of starting in t9)]", // look-late
        I, // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Starting(1, t9, rest 1)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("holding-explicit", &[
        "Holding(1,7)", // offer
        "Checking(1; rest 0, reading) [Read(t1)]", // look
        "Asking(1: Claude Code is asking a question; rest 0) [Refused(1, Claude Code is asking a question, copy)]", // look-asking
        "Open [Skipped(1, the terminal t1 is gone)]", // look-no-agent
        "Checking(1; rest 0, reading) [Read(t1)]", // look-ready
        "Checking(1; rest 0, reading) [Read(t1)]", // look-capped
        "Checking(1; rest 0, reading) [Read(t1)]", // look-settled
        "Checking(1; rest 0, reading) [Read(t1)]", // look-late
        "Holding(1 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Holding(1,8)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("checking-explicit-reading", &[
        "Checking(1; rest 1, reading)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        "Asking(1: could not read Claude Code's screen: it did not answer; rest 0) [Refused(1, could not read Claude Code's screen: it did not answer, copy)]", // look-late
        "Asking(1: you typed in the agent's terminal a moment ago; rest 0 typed) [Refused(1, you typed in the agent's terminal a moment ago, copy)]", // person-typed
        "Checking(1; rest 0, settling until 1000) [Wake(1000)]", // screen-empty-line
        "Asking(1: there is text on Claude Code's input line already; rest 0) [Refused(1, there is text on Claude Code's input line already, copy)]", // screen-draft
        "Asking(1: Claude Code is asking you to choose; rest 0) [Refused(1, Claude Code is asking you to choose, copy)]", // screen-asks
        "Checking(1; rest 0, settling until 1000) [Wake(1000)]", // screen-changed
        "Asking(1: there is text on Claude Code's input line already; rest 0) [Refused(1, there is text on Claude Code's input line already, copy)]", // screen-text-landed
        "Asking(1: could not read Claude Code's screen: the terminal went away; rest 0) [Refused(1, could not read Claude Code's screen: the terminal went away, copy)]", // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Checking(1; rest 1, reading)", // offer-explicit
        "Asking(1: rundr cannot see Claude Code's input line; rest 0) [Refused(1, rundr cannot see Claude Code's input line, copy+anyway)]", // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("checking-explicit-settling", &[
        "Checking(1; rest 1, settling until 1000)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        "Checking(1; rest 0, rereading) [Read(t1)]", // look-settled
        "Checking(1; rest 0, rereading) [Read(t1)]", // look-late
        "Asking(1: you typed in the agent's terminal a moment ago; rest 0 typed) [Refused(1, you typed in the agent's terminal a moment ago, copy)]", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Checking(1; rest 1, settling until 1000)", // offer-explicit
        I, // screen-shell
        I, // answer-copy
        I, // answer-anyway
        I, // answer-cancel
    ]),
    ("asking-prompt", &[
        "Asking(1: Claude Code is asking you to choose; rest 1)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Asking(1: Claude Code is asking you to choose; rest 0 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Asking(1: Claude Code is asking you to choose; rest 1)", // offer-explicit
        I, // screen-shell
        "Open [Copy(1, message 1)]", // answer-copy
        I, // answer-anyway
        "Open [Cancelled(1)]", // answer-cancel
    ]),
    ("asking-unknown", &[
        "Asking(1: rundr cannot see Claude Code's input line; rest 1)", // offer
        I, // look
        I, // look-asking
        I, // look-no-agent
        I, // look-ready
        I, // look-capped
        I, // look-settled
        I, // look-late
        "Asking(1: rundr cannot see Claude Code's input line; rest 0 typed)", // person-typed
        I, // screen-empty-line
        I, // screen-draft
        I, // screen-asks
        I, // screen-changed
        I, // screen-text-landed
        I, // screen-failed
        I, // sent
        I, // sent-failed
        I, // started
        I, // started-failed
        "Open", // withdraw
        I, // hurry
        "Open", // leave
        "Asking(1: rundr cannot see Claude Code's input line; rest 1)", // offer-explicit
        I, // screen-shell
        "Open [Copy(1, message 1)]", // answer-copy
        "Typing(1; rest 0, pasted) [Type(t1, \"\\u{1b}[200~message 1\\u{1b}[201~\", [1])]", // answer-anyway
        "Open [Cancelled(1)]", // answer-cancel
    ]),
];
