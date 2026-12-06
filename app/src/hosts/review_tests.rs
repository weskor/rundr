//! Window tests of Review (`rundr-feature-review`): they start a `Rundr` or drive a Change view over the window's own view state (a window over a fixture, a fake `claude`, a real worktree, the send and ask dialogs), so
//! they stay in the app. What they hold: asking the agent, the commits and "Since…" sources, the discussion's jumps, the files and the buffer, the cards, the gate in front of the dwell, the kinds of files, the
//! diff's options, sending a review and telling the agent about the notes, the split layout, the ticks and the uncommitted changes.

mod ask_tests;
mod commits_tests;
mod discuss_tests;
mod files_tests;
mod fixes_tests;
mod gate_tests;
mod kinds_tests;
mod note_tests;
mod options_tests;
mod send_tests;
mod since_tests;
mod split_tests;
mod tellnotes_tests;
mod ticks_tests;
mod uncommitted_tests;
mod ws_jump_tests;
