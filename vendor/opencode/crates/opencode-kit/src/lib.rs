//! The two modules of OpenCode (Rune)'s `opencode-kit` that `opencode-ui` and `opencode-code-view` use, and nothing of the crate's client of the OpenCode
//! server (HTTP, sockets, certificates), which rundr does not talk to. `path` and `plain_error` are the upstream files, unchanged.

pub mod path;
pub mod plain_error;

/// `client::encode_component` as `path` calls it: the one function of upstream's `client` module that these two files need, copied from it.
pub(crate) mod client {
    /// `encodeURIComponent`, for a query value.
    pub(crate) fn encode_component(s: &str) -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    }
}
