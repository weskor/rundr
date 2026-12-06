//! What rundr sees in a terminal: `rundr automation why [<terminal address>|--space NAME]`, and the same answer in the Automations page's "Why isn't it sending?" panel (`why_panel`). The command and its
//! tests are `rundr_service::why`; this is what the window gives it: the programs rundr knows and the engine's status.

use rundr_service::why::Hooks;
pub use rundr_service::why::{CoreSource, Source};

/// The command as the binary runs it: the user's core.
pub fn main(args: &[String]) -> i32 {
    rundr_service::why::main(args, &Hooks { programs: crate::automations::cli::programs(), engine: crate::automations::cli::status_words })
}
