use rundr_explain::instructions::{Instructions, MAX_CHARS};
use rundr_explain::model::{InstructionsScope, WalkthroughMeta};

/// Whether a walkthrough written with `meta`'s instructions was not written with the ones that `applying` is: true where the hash of the text that applies
/// now differs from the recorded one, where some were recorded and none apply now, and where none were recorded and some apply now.
pub fn instructions_changed(meta: &WalkthroughMeta, applying: Option<&Instructions>) -> bool {
    match (meta.instructions.as_ref(), applying) {
        (None, None) => false,
        (Some(recorded), Some(now)) => recorded.sha256 != now.sha256(),
        (Some(_), None) | (None, Some(_)) => true,
    }
}

/// The repository's name, from its key (`rundr-5c1e9a3f`: its name and eight hex digits).
pub fn repo_name(key: &str) -> &str {
    match key.rsplit_once('-') {
        Some((name, hash)) if !name.is_empty() && hash.len() == 8 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => name,
        _ => key,
    }
}

/// The scope as a word of a sentence: "global", "repository" or "file".
pub fn scope_word(scope: InstructionsScope) -> &'static str {
    match scope {
        InstructionsScope::Global => "global",
        InstructionsScope::Repo => "repository",
        InstructionsScope::File => "file",
    }
}

/// What the dialog says applies to the repository: the first line under its title.
pub fn applies_words(applying: Option<&Instructions>) -> String {
    let which = match applying.map(|i| i.scope) {
        Some(InstructionsScope::Repo) => "its own instructions",
        Some(InstructionsScope::Global) => "the global instructions (Settings)",
        Some(InstructionsScope::File) => "an instructions file",
        None => "none",
    };
    format!("Applies to this repository: {which}")
}

/// The dialog's counter: how much of the cap the text uses.
pub fn counter(chars: usize) -> String {
    format!("{chars} of {MAX_CHARS}")
}
