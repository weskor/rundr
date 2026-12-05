//! Links in terminal text: Ghostty's URL and file path pattern, what a match
//! points to, and handing it to the system to open.

use fancy_regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

/// Ghostty's default link pattern (`src/config/url.zig`), unchanged.
static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    let schemes = r"https?://|mailto:|ftp://|file:|ssh:|git://|ssh://|tel:|magnet:|ipfs://|ipns://|gemini://|gopher://|news:";
    let ipv6 = r"(?:\[[:0-9a-fA-F]+(?:[:0-9a-fA-F]*)+\](?::[0-9]+)?)";
    let scheme_chars = r"[\w\-.~:/?#@!$&*+,;=%]";
    let path_chars = r"[\w\-.~:\/?#@!$&*+;=%]";
    let bracketed = r"(?:[\(\[]\w*[\)\]])?";
    let no_trailing_punctuation = r"(?<![,.])";
    let no_trailing_colon = r"(?<!:)";
    let dotted = r"(?=[\w\-.~:\/?#@!$&*+;=%]*\.)";
    let undotted = r"(?![\w\-.~:\/?#@!$&*+;=%]*\.)";
    let dotted_spaces = r"(?:(?<!:) (?!\w+:\/\/)(?!\.{0,2}\/)(?!~\/)[\w\-.~:\/?#@!$&*+;=%]*[\/.])*";
    let any_spaces = r"(?:(?<!:) (?!\w+:\/\/)(?!\.{0,2}\/)(?!~\/)[\w\-.~:\/?#@!$&*+;=%]+)*";
    let rooted = r"(?:\.\.\/|\.\/|(?<!\w)~\/|(?:[\w][\w\-.]*\/)*(?<!\w)\$[A-Za-z_]\w*\/|\.[\w][\w\-.]*\/|(?<![\w~\/])\/(?!\/))";
    let scheme_url = format!("(?:{schemes})(?:{ipv6}|{scheme_chars}+{bracketed})+{no_trailing_punctuation}");
    let rooted_path = format!(
        "{rooted}(?:{dotted}{path_chars}+{dotted_spaces}{no_trailing_colon}|{undotted}{path_chars}+{any_spaces}{no_trailing_colon})"
    );
    let bare_path = format!(r"{dotted}(?<!\$\d*)(?<!\w)[\w][\w\-.]*\/{path_chars}+{no_trailing_colon}");
    Regex::new(&format!("{scheme_url}|{rooted_path}|{bare_path}")).expect("link pattern")
});

/// The link in `text` that covers byte `at`.
pub fn find(text: &str, at: usize) -> Option<Range<usize>> {
    for m in PATTERN.find_iter(text) {
        let m = m.ok()?;
        if m.start() > at {
            return None;
        }
        if at < m.end() {
            return Some(m.range());
        }
    }
    None
}

/// The address-shaped word under the pointer, excluding surrounding punctuation.
pub fn word(text: &str, at: usize) -> Option<Range<usize>> {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '/' | '.');
    if !text.get(at..)?.chars().next().is_some_and(allowed) {
        return None;
    }
    let start = text[..at].char_indices().rev().find(|(_, c)| !allowed(*c)).map_or(0, |(i, c)| i + c.len_utf8());
    let end = text[at..].char_indices().find(|(_, c)| !allowed(*c)).map_or(text.len(), |(i, _)| at + i);
    let trimmed = text[start..end].trim_matches('.');
    let start = start + text[start..end].len() - text[start..end].trim_start_matches('.').len();
    let end = start + trimmed.len();
    (start <= at && at < end).then_some(start..end)
}

/// Bare addresses refer to the hovered terminal's machine, never its names.
pub fn terminal_address<'a>(word: &str, source: &str, live: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let address = if word.contains('/') {
        word.to_owned()
    } else {
        // The machine-qualified form (`machine/id`) of a bare id, as rundr-core's `mirror::qualify`.
        source.split_once('/').map_or_else(|| word.to_owned(), |(machine, _)| format!("{machine}/{word}"))
    };
    live.into_iter().any(|a| a == address).then_some(address)
}

/// What a link opens with the system: an address. (A file path is not one: it opens in rundr's own viewer, `terminal::PathLink`.)
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Url(String),
}

/// The schemes the system's opener is handed without a question, from a terminal or a file: web and mail addresses. Nothing else (a `file:` URL, `smb:`,
/// `x-apple.systempreferences:`, a path...) is resolved locally by `open`/`xdg-open`, which on macOS runs an app or a `.command`.
pub const OPENABLE: [&str; 3] = ["http", "https", "mailto"];

/// The editor schemes: a link with one opens a file in another app, so it is ALWAYS asked about first (`doubt`: not a web scheme) and only [`open_asked`], which
/// the question's Open calls, hands it to the opener. [`open`] refuses them.
pub const EDITORS: [&str; 4] = ["vscode", "vscode-insiders", "cursor", "zed"];

/// The scheme of `link`, trimmed and lower-cased (`https:`, `mailto:`, `ssh:`...); None for a word without one (a path).
pub fn scheme(link: &str) -> Option<String> {
    let (s, _) = link.trim().split_once(':')?;
    let valid = s.len() > 1 && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    valid.then(|| s.to_ascii_lowercase())
}

/// Whether the system's opener may be handed `url` without a question: one of [`OPENABLE`] after trimming and lower-casing its scheme, and no control character in it.
pub fn is_openable(url: &str) -> bool {
    let url = url.trim();
    !url.chars().any(char::is_control) && scheme(url).is_some_and(|s| OPENABLE.contains(&s.as_str()))
}

/// Whether `url` is an editor link ([`EDITORS`], scheme trimmed and lower-cased, no control character in it): one that is asked about and opened only by [`open_asked`].
pub fn is_editor(url: &str) -> bool {
    let url = url.trim();
    !url.chars().any(char::is_control) && scheme(url).is_some_and(|s| EDITORS.contains(&s.as_str()))
}

/// The address a link is, if it has a scheme (`https:`, `mailto:`, `ssh:`...); a word without one is not an address. Trimmed.
pub fn url(link: &str) -> Option<Target> {
    scheme(link).map(|_| Target::Url(link.trim().to_owned()))
}

/// What a link's target says that makes it worth asking about before it opens (OpenCode's OSC 8 rule,
/// `terminal-surface/src/osc8.rs`: a link whose text and target differ, or whose scheme is not a web one, is
/// confirmed so a program can't dress one address up as another). A link that is plainly what it says and
/// goes to `http` or `https` opens as it always has, with no question; nothing opens by itself. (A `file:` URL
/// never goes to the system: see [`file_path`].)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doubt {
    /// The program marked the link (OSC 8) with text that is not its target.
    pub text_differs: bool,
    /// The target is not `http` or `https`.
    pub odd_scheme: bool,
}

/// Whether the link `target`, shown as `shown` when the program marked it (OSC 8; none for a URL or path found in
/// the text, which is its own text), must be confirmed first: see [`Doubt`].
pub fn doubt(target: &Target, shown: Option<&str>) -> Option<Doubt> {
    let Target::Url(url) = target;
    let bare = |s: &str| s.trim().trim_end_matches('/').to_owned();
    let text_differs = shown.is_some_and(|text| bare(text) != bare(url));
    let odd_scheme = !scheme(url).is_some_and(|s| s == "http" || s == "https");
    (text_differs || odd_scheme).then_some(Doubt { text_differs, odd_scheme })
}

/// Whether `url` is a `file:` URL.
pub fn is_file(url: &str) -> bool {
    scheme(url).is_some_and(|s| s == "file")
}

/// The path on this computer a `file:` URL names (`file:///a/b`, `file://localhost/a/b`, `file:/a/b`), percent-decoded, without a query or fragment. None for
/// another host or what is not an absolute path. A file is never opened by the system (on macOS `open x.command` runs it): the path goes the way a path in the
/// text does, to rundr's own viewer (`terminal::PathLink`).
pub fn file_path(url: &str) -> Option<String> {
    if !is_file(url) {
        return None;
    }
    let rest = url.trim().get("file:".len()..)?;
    let path = match rest.strip_prefix("//") {
        Some(authority) => {
            let (host, path) = authority.split_at(authority.find('/')?);
            (host.is_empty() || host.eq_ignore_ascii_case("localhost")).then_some(path)?
        }
        None => rest,
    };
    let path = path.split(['?', '#']).next().unwrap_or_default();
    if !path.starts_with('/') {
        return None;
    }
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = path.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok().filter(|p| !p.chars().any(char::is_control))
}

type Opener = Box<dyn Fn(&Target)>;

thread_local! {
    /// What opens links on this thread instead of the system (a test's recorder, a headless scene's nothing).
    static OPENER: std::cell::RefCell<Option<Opener>> = const { std::cell::RefCell::new(None) };
}

/// Puts `opener` in the place of the system's for links opened on this thread, or the system's again with `None`:
/// the one seam tests and headless scenes use so that nothing real is ever launched.
pub fn set_opener(opener: Option<Opener>) {
    OPENER.with(|o| *o.borrow_mut() = opener);
}

/// Hands the target to the system (xdg-open, open on macOS, explorer on Windows), trimmed. Only an address of [`OPENABLE`]: anything else (an editor link, a `file:` URL,
/// a path, another scheme) is dropped, whoever asks. An editor link goes through [`open_asked`].
pub fn open(target: &Target) {
    let Target::Url(url) = target;
    if !is_openable(url) {
        tracing::warn!("a link that is not a web or mail address is not handed to the system without a question");
        return;
    }
    hand_over(url);
}

/// [`open`] for a link the person has just been asked about and answered Open: also an editor link ([`EDITORS`]). Only the link question's confirm calls this;
/// anything outside both lists is dropped as in [`open`].
pub fn open_asked(target: &Target) {
    let Target::Url(url) = target;
    if !is_openable(url) && !is_editor(url) {
        tracing::warn!("a link that is not a web, mail or editor address is not handed to the system");
        return;
    }
    hand_over(url);
}

fn hand_over(url: &str) {
    let target = &Target::Url(url.trim().to_owned());
    if OPENER.with(|o| o.borrow().as_ref().map(|f| f(target)).is_some()) {
        return;
    }
    let arg = match target {
        Target::Url(u) => std::ffi::OsStr::new(u),
    };
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    let spawned = std::process::Command::new(opener)
        .arg(arg)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match spawned {
        // Reaped off the UI thread so it never lingers as a zombie.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => tracing::warn!("cannot run {opener}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(text: &str) -> Option<&str> {
        PATTERN.find(text).unwrap().map(|m| m.as_str())
    }

    /// Ghostty's own cases (`src/config/url.zig`).
    #[test]
    fn matches_like_ghostty() {
        let cases = [
            ("hello https://example.com world", "https://example.com"),
            ("https://example.com/foo(bar) more", "https://example.com/foo(bar)"),
            ("https://example.com/foo(bar)baz more", "https://example.com/foo(bar)baz"),
            ("Link inside (https://example.com) parens", "https://example.com"),
            ("Link period https://example.com. More text.", "https://example.com"),
            ("Link trailing comma https://example.com, more text.", "https://example.com"),
            ("Link in double quotes \"https://example.com\" and more", "https://example.com"),
            ("Link in single quotes 'https://example.com' and more", "https://example.com"),
            ("some file with https://google.com https://duckduckgo.com links.", "https://google.com"),
            ("and links in it. links https://yahoo.com mailto:test@example.com ssh://1.2.3.4", "https://yahoo.com"),
            ("also match http://example.com non-secure links", "http://example.com"),
            ("match tel://+12123456789 phone numbers", "tel://+12123456789"),
            ("match with query url https://example.com?query=1&other=2 and more text.", "https://example.com?query=1&other=2"),
            (
                "url with dashes [mode 2027](https://github.com/contour-terminal/terminal-unicode-core) for better unicode support",
                "https://github.com/contour-terminal/terminal-unicode-core",
            ),
            ("dot.http://example.com", "http://example.com"),
            ("weird characters https://example.com/~user/?query=1&other=2#hash and more", "https://example.com/~user/?query=1&other=2#hash"),
            ("square brackets https://example.com/[foo] and more", "https://example.com/[foo]"),
            (
                "[13]:TooManyStatements: TempFile#assign_temp_file_to_entity has approx 7 statements [https://example.com/docs/Too-Many-Statements.md]",
                "https://example.com/docs/Too-Many-Statements.md",
            ),
            ("match ftp://example.com ftp links", "ftp://example.com"),
            ("match file://example.com file links", "file://example.com"),
            ("match ssh://example.com ssh links", "ssh://example.com"),
            ("match git://example.com git links", "git://example.com"),
            ("/tmp/test.txt http://www.google.com", "/tmp/test.txt"),
            ("match tel:+18005551234 tel links", "tel:+18005551234"),
            ("match magnet:?xt=urn:btih:1234567890 magnet links", "magnet:?xt=urn:btih:1234567890"),
            ("match ipfs://QmSomeHashValue ipfs links", "ipfs://QmSomeHashValue"),
            ("match ipns://QmSomeHashValue ipns links", "ipns://QmSomeHashValue"),
            ("match gemini://example.com gemini links", "gemini://example.com"),
            ("match gopher://example.com gopher links", "gopher://example.com"),
            ("match news:comp.infosystems.www.servers.unix news links", "news:comp.infosystems.www.servers.unix"),
            ("/Users/ghostty.user/code/example.py", "/Users/ghostty.user/code/example.py"),
            ("/Users/ghostty.user/code/../example.py", "/Users/ghostty.user/code/../example.py"),
            ("/Users/ghostty.user/code/../example.py hello world", "/Users/ghostty.user/code/../example.py"),
            ("../example.py", "../example.py"),
            ("../example.py ", "../example.py"),
            ("first time ../example.py contributor ", "../example.py"),
            ("[link](/home/user/ghostty.user/example)", "/home/user/ghostty.user/example"),
            ("Serving HTTP on :: port 8000 (http://[::]:8000/)", "http://[::]:8000/"),
            ("IPv6 address https://[2001:db8::1]:8080/path", "https://[2001:db8::1]:8080/path"),
            ("IPv6 localhost http://[::1]:3000", "http://[::1]:3000"),
            ("Complex IPv6 https://[2001:db8:85a3:8d3:1319:8a2e:370:7348]:443/", "https://[2001:db8:85a3:8d3:1319:8a2e:370:7348]:443/"),
            ("IPv6 with path https://[2001:db8::1]/path/to/resource", "https://[2001:db8::1]/path/to/resource"),
            ("IPv6 with query https://[2001:db8::1]:8080/api?param=value&other=123", "https://[2001:db8::1]:8080/api?param=value&other=123"),
            ("IPv6 compressed http://[2001:db8::]:80/", "http://[2001:db8::]:80/"),
            ("IPv6 multiple zeros http://[2001:0:0:0:0:0:0:1]", "http://[2001:0:0:0:0:0:0:1]"),
            ("IPv6 link-local https://[fe80::1234:5678:9abc]", "https://[fe80::1234:5678:9abc]"),
            ("IPv6 multicast http://[ff02::1]/stream", "http://[ff02::1]/stream"),
            ("IPv6 in markdown [link](http://[2001:db8::1]/docs)", "http://[2001:db8::1]/docs"),
            ("./spaces-end.   ", "./spaces-end."),
            ("./space middle", "./space middle"),
            ("../test folder/file.txt", "../test folder/file.txt"),
            ("/tmp/test folder/file.txt", "/tmp/test folder/file.txt"),
            ("/tmp/test  folder/file.txt", "/tmp/test"),
            ("diff --git a/src/font/shaper/harfbuzz.zig b/src/font/shaper/harfbuzz.zig", "a/src/font/shaper/harfbuzz.zig"),
            ("/tmp/foo /tmp/bar", "/tmp/foo"),
            ("/tmp/foo.txt /tmp/bar.txt", "/tmp/foo.txt"),
            ("src/config/url.zig", "src/config/url.zig"),
            ("app/folder/file.rb:1", "app/folder/file.rb:1"),
            ("modified:   src/config/url.zig", "src/config/url.zig"),
            ("lib/ghostty/terminal.zig:42:10", "lib/ghostty/terminal.zig:42:10"),
            ("some-pkg/src/file.txt more text", "some-pkg/src/file.txt"),
            ("src/foo.c,baz.txt", "src/foo.c"),
            ("~/foo/bar.txt", "~/foo/bar.txt"),
            ("open ~/Documents/notes.md please", "~/Documents/notes.md"),
            ("~/.config/ghostty/config", "~/.config/ghostty/config"),
            ("directory: ~/src/ghostty-org/ghostty", "~/src/ghostty-org/ghostty"),
            ("$HOME/src/config/url.zig", "$HOME/src/config/url.zig"),
            ("space dir: $PWD/src/ghostty/main.zig", "$PWD/src/ghostty/main.zig"),
            ("foo/$BAR/baz", "foo/$BAR/baz"),
            (".foo/bar/$VAR", ".foo/bar/$VAR"),
            (".config/ghostty/config", ".config/ghostty/config"),
            ("loaded from .local/share/ghostty/state.db now", ".local/share/ghostty/state.db"),
            ("../some/where", "../some/where"),
            ("  - shared/src/foo/SomeItem.m:12, shared/src/", "shared/src/foo/SomeItem.m:12"),
            ("foo.local/share", "foo.local/share"),
            ("2024/report.txt", "2024/report.txt"),
            ("./foo bar,baz", "./foo bar"),
            ("/tmp/foo bar,baz", "/tmp/foo bar"),
            ("./.config/ghostty: Needs upstream (main)", "./.config/ghostty"),
            ("./Downloads: Operation not permitted", "./Downloads"),
        ];
        for (input, expect) in cases {
            assert_eq!(first(input), Some(expect), "{input:?}");
        }
        for input in ["input/output", "foo/bar", "$10/bar", "$10/$20", "$10/bar.txt", "foo/bar,baz.txt", "foo$BAR/baz.txt", "foo~/bar.txt", "// foo bar", "//foo"] {
            assert_eq!(first(input), None, "{input:?}");
        }
    }

    #[test]
    fn finds_the_link_under_the_pointer() {
        let text = "see https://a.com and /tmp/x.txt.";
        assert_eq!(find(text, 0), None);
        assert_eq!(find(text, 4).map(|r| &text[r]), Some("https://a.com"));
        assert_eq!(find(text, 16).map(|r| &text[r]), Some("https://a.com"));
        assert_eq!(find(text, 17), None);
        assert_eq!(find(text, 25).map(|r| &text[r]), Some("/tmp/x.txt."));
    }

    #[test]
    fn extracts_address_words_at_the_pointer() {
        for (text, expected) in [
            ("<t1hg>", "t1hg"),
            ("[\"macbook/t2w\"]", "macbook/t2w"),
            ("terminal=t1hg,", "t1hg"),
            ("'my-machine_2/t2w'.", "my-machine_2/t2w"),
            ("before t1hg after", "t1hg"),
            ("é t1hg", "t1hg"),
            ("<build.box/t1>.", "build.box/t1"),
            ("1.2.3.4/t1", "1.2.3.4/t1"),
            ("...t1hg.", "t1hg"),
        ] {
            let at = text.find(expected).unwrap();
            for (i, _) in expected.char_indices() {
                assert_eq!(word(text, at + i).map(|r| &text[r]), Some(expected), "{text}");
            }
        }
        for (text, at) in [("<t1>", 0), ("t1 ", 2), ("", 0), ("t1", 2), ("é", 1)] {
            assert_eq!(word(text, at), None);
        }
    }

    #[test]
    fn matches_only_live_addresses_relative_to_the_source_machine() {
        let live = ["t1", "t2", "macbook/t1", "macbook/t2w", "my-machine_2/t3", "build.box/t1", "box/t1"];
        for (word, source, expected) in [
            ("t1", "t2", Some("t1")),
            ("t1", "macbook/t2w", Some("macbook/t1")),
            ("t1", "build.box/t2", Some("build.box/t1")),
            ("t2", "macbook/t1", None),
            ("macbook/t2w", "t1", Some("macbook/t2w")),
            ("my-machine_2/t3", "macbook/t1", Some("my-machine_2/t3")),
            ("t99", "t1", None),
            ("Build", "t1", None),
            ("t", "t1", None),
            ("other/t1", "t1", None),
            ("macbook/t1/extra", "t1", None),
        ] {
            assert_eq!(terminal_address(word, source, live), expected.map(str::to_owned), "{word} in {source}");
        }
    }

    #[test]
    fn dotted_machines_never_match_a_different_suffix_machine() {
        let text = "<build.box/t1>.";
        let range = word(text, text.find("t1").unwrap()).unwrap();
        assert_eq!(&text[range.clone()], "build.box/t1");
        assert_eq!(terminal_address(&text[range.clone()], "t2", ["box/t1"]), None);
        assert_eq!(terminal_address(&text[range], "t2", ["box/t1", "build.box/t1"]), Some("build.box/t1".into()));
    }

    #[test]
    fn only_addresses_with_a_scheme_are_urls() {
        assert_eq!(url("https://a.com/x"), Some(Target::Url("https://a.com/x".into())));
        assert_eq!(url("mailto:a@b.example"), Some(Target::Url("mailto:a@b.example".into())));
        assert_eq!(url("src/main.rs"), None);
        assert_eq!(url("src/main.rs:42:7"), None);
        assert_eq!(url("/etc/hosts"), None);
    }

    #[test]
    fn a_file_url_names_a_path_of_this_computer_and_never_goes_to_the_system() {
        for (url, path) in [
            ("file:///tmp/x.command", Some("/tmp/x.command")),
            ("FILE:///tmp/a%20b.txt", Some("/tmp/a b.txt")),
            ("file://localhost/etc/hosts", Some("/etc/hosts")),
            ("file:/etc/hosts", Some("/etc/hosts")),
            ("file:///tmp/x.rs#L3", Some("/tmp/x.rs")),
            ("file:///tmp/d/", Some("/tmp/d/")),
            ("file://other-host/etc/hosts", None),
            ("file://", None),
            ("file:relative", None),
            ("file:///tmp/a%00b", None),
            ("file:///tmp/%ff", None),
            ("https://example.com/", None),
        ] {
            assert_eq!(file_path(url).as_deref(), path, "{url}");
        }
    }

    /// What the system's opener is handed from a terminal, whatever the caller checked before: web and mail addresses by `open`; the editor schemes only by
    /// `open_asked` (the question's Open) and never by `open`; every other row is refused by both.
    #[test]
    fn the_system_opener_is_handed_web_and_mail_addresses_and_only_when_asked_editor_ones() {
        // Web and mail rows: `open` and `open_asked` hand them over; editor rows: only `open_asked`; refused rows: neither.
        let web: &[(&str, Option<&str>)] = &[
            ("http://example.com/a", Some("http://example.com/a")),
            ("https://example.com/a", Some("https://example.com/a")),
            ("mailto:a@b.c", Some("mailto:a@b.c")),
            ("HTTP://EXAMPLE.COM/", Some("HTTP://EXAMPLE.COM/")),
            ("  https://example.com/a \n", Some("https://example.com/a")),
        ];
        let editors: &[(&str, &str)] = &[
            ("vscode://file/home/a/x.rs:3", "vscode://file/home/a/x.rs:3"),
            ("vscode-insiders://file/home/a/x.rs", "vscode-insiders://file/home/a/x.rs"),
            ("cursor://file/home/a/x.rs:3:1", "cursor://file/home/a/x.rs:3:1"),
            ("zed://file/home/a/x.rs", "zed://file/home/a/x.rs"),
            ("VSCODE://file/home/a/x.rs", "VSCODE://file/home/a/x.rs"),
            ("  Zed://file/a \n", "Zed://file/a"),
        ];
        let refused: &[&str] = &[
            "file:///tmp/x.command",
            "FILE:///Applications/Some.app",
            " file:///tmp/x.command",
            "/Applications/Some.app",
            "Some.app/Contents",
            "~/x.command",
            "javascript:alert(1)",
            "x-apple.systempreferences:com.apple.preference.security",
            "smb://host/share",
            "ssh://host",
            "tel:+123",
            "vscodes://file/a",
            "code://file/a",
            "",
            "https://example.com/\x1b[31m",
            "https://example.com/\r\nfile:///tmp/x",
            "mailto:a@b.c\0",
            "vscode://file/a\x1b[31m",
            "zed://file/a\r\nssh://host",
        ];
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = seen.clone();
        set_opener(Some(Box::new(move |t| log.borrow_mut().push(t.clone()))));
        let handed = |f: fn(&Target), link: &str| {
            seen.borrow_mut().clear();
            f(&Target::Url(link.to_owned()));
            seen.borrow().clone()
        };
        let one = |u: &str| vec![Target::Url(u.to_owned())];
        for (link, opened) in web {
            let expected: Vec<Target> = opened.iter().map(|u| Target::Url((*u).to_owned())).collect();
            assert_eq!(handed(open, link), expected, "open {link:?}");
            assert_eq!(handed(open_asked, link), expected, "open_asked {link:?}");
            assert!(!is_editor(link), "{link:?}");
        }
        for (link, opened) in editors {
            assert!(is_editor(link) && !is_openable(link), "{link:?}");
            assert!(doubt(&Target::Url((*link).to_owned()), Some(link)).is_some_and(|d| d.odd_scheme), "{link:?} is asked about even when its text is its target");
            assert!(handed(open, link).is_empty(), "never opened without the question: {link:?}");
            assert_eq!(handed(open_asked, link), one(opened), "opened once asked: {link:?}");
        }
        for link in refused {
            assert!(handed(open, link).is_empty(), "open {link:?}");
            assert!(handed(open_asked, link).is_empty(), "open_asked {link:?}");
        }
        set_opener(None);
    }

    #[test]
    fn an_address_with_space_or_odd_case_is_still_the_scheme_it_is() {
        assert_eq!(url(" FILE:///tmp/x"), Some(Target::Url("FILE:///tmp/x".into())));
        assert!(is_file(" FILE:///tmp/x"));
        assert_eq!(file_path(" FILE:///tmp/a%20b").as_deref(), Some("/tmp/a b"));
        assert_eq!(url("/Applications/X.app"), None);
        assert_eq!(url("~/x.command"), None);
        assert!(doubt(&Target::Url(" HTTPS://example.com".into()), None).is_none());
    }

    #[test]
    fn only_links_that_are_not_what_they_say_or_not_web_ones_are_in_doubt() {
        let url = |u: &str| Target::Url(u.to_owned());
        let doubt = |u: &str, shown: Option<&str>| doubt(&url(u), shown);
        // Found in the text: its own text. Web and file links open as they always did.
        assert_eq!(doubt("https://example.com/a", None), None);
        assert_eq!(doubt("http://example.com", None), None, "plain http is what it says");
        assert_eq!(doubt("file:///tmp/x", None), Some(Doubt { text_differs: false, odd_scheme: true }), "a file: URL is never trusted like a web page");
        // The program's own text, when it is the target (with or without a closing slash), is nothing to ask.
        assert_eq!(doubt("https://example.com/", Some("https://example.com")), None);
        assert_eq!(doubt("https://example.com", Some(" https://example.com/ ")), None);
        // A different text is what the check is for; so is the scheme, whatever the text says.
        assert_eq!(doubt("https://evil.example/x", Some("github.com")), Some(Doubt { text_differs: true, odd_scheme: false }));
        assert_eq!(doubt("https://github.com.evil.example", Some("https://github.com")), Some(Doubt { text_differs: true, odd_scheme: false }));
        assert_eq!(doubt("ssh://host", None), Some(Doubt { text_differs: false, odd_scheme: true }));
        assert_eq!(doubt("mailto:a@b.c", Some("a@b.c")), Some(Doubt { text_differs: true, odd_scheme: true }));
        assert_eq!(doubt("tel:+123", Some("tel:+123")), Some(Doubt { text_differs: false, odd_scheme: true }));
        assert_eq!(doubt("HTTPS://example.com", None), None, "schemes are case-blind");
    }

}
