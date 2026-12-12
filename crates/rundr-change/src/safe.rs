//! What may be done with text and addresses that come from a forge, which are not trusted: the description and the notes of a thread made safe to draw (`sanitize`), and which
//! address may be opened (`open_rule`). Pure; the Overview, the thread cards under the lines of Review, the send dialog and the toasts of the window use the same rules.
//!
//! The kit's `Markdown` draws what `sanitize` has read once: an image becomes its alt text and address as text (nothing is fetched: the kit is given no pictures to show), a link whose address is not
//! `https://` is its text with the address after it as code (it is not a link at all), and a bare `https://` address is made a link. A link that is left opens only after its whole address was in its
//! tooltip, and only through the opener a link in a terminal uses (never by itself): the window's `open_url`.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeWithOffset};
use rundr_explain::forge;
use std::ops::Range;

/// What may be done with an address from the forge's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// `https://` on the origin's own host.
    Origin,
    /// `https://` anywhere else: opened only after its whole address was in the tooltip.
    Https,
    /// Not `https://` (a script, a file, `http://`, a relative address): never opened.
    Refused,
}

pub fn open_rule(url: &str, host: &str) -> Link {
    if forge::safe_url(url, host).is_some() {
        Link::Origin
    } else if forge::https_host(url).is_some() {
        Link::Https
    } else {
        Link::Refused
    }
}

/// The parser options the kit's Markdown reads with.
fn options() -> Options {
    Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS
}

/// The words a link to `url` shows in `source` (what the kit draws, so the output of [`sanitize`]): what the person reads there is not necessarily where it goes. When several links go to
/// `url`, the first whose words are not the address itself (the one most worth a question), else the first; none means empty words, which are never the address. `bare` is the terminal's
/// rule for "the text is its target" (`rundr_term::links::doubt`): spaces and a closing slash do not count.
pub fn link_text(source: &str, url: &str) -> String {
    let bare = |s: &str| s.trim().trim_end_matches('/').to_owned();
    let mut events = Parser::new_ext(source, options()).into_offset_iter();
    let mut found: Vec<String> = Vec::new();
    while let Some((event, _)) = events.next() {
        if let Event::Start(Tag::Link { dest_url, .. }) = event {
            let text = inner_text(&mut events);
            if *dest_url == *url {
                found.push(text);
            }
        }
    }
    let at = found.iter().position(|text| bare(text) != bare(url)).unwrap_or(0);
    found.into_iter().nth(at).unwrap_or_default()
}

/// Text that is read as itself when drawn as Markdown: the characters that mean something are escaped.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\`*_{}[]<>()#+-.!|~&".contains(c) {
            out.push('\\');
        }
        out.push(if c == '\n' { ' ' } else { c });
    }
    out
}

/// `text` as an inline code span (a fence longer than any run of backticks inside it, and a space inside the fence where it touches one).
fn code(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{}{pad}{fence}", text.replace('\n', " "))
}

/// The text of the events up to the end matching the start just read: everything the kit draws of it as words (text, code, raw HTML, breaks).
fn inner_text<'a>(events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>) -> String {
    let (mut depth, mut text) = (1, String::new());
    for (event, _) in events {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            // Raw HTML in the words is drawn as text by the kit, so it is part of what is read.
            Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) => text.push_str(&t),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {}
        }
    }
    text
}

/// The bare `https://` addresses of `text` as `(start, end)` byte offsets: a run that starts a word and goes to the next space, minus the
/// punctuation that ends a sentence and a closing bracket that has no opening one.
fn bare_addresses(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("https://") {
        let start = from + at;
        from = start + 8;
        let word_start = start == 0 || text[..start].chars().next_back().is_some_and(|c| c.is_whitespace() || c == '(');
        if !word_start {
            continue;
        }
        let mut end = start + text[start..].find(|c: char| c.is_whitespace() || c == '<' || c == '>').unwrap_or(text.len() - start);
        loop {
            let last = text[start..end].chars().next_back();
            let opens = text[start..end].matches('(').count();
            let closes = text[start..end].matches(')').count();
            match last {
                Some('.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"') => end -= 1,
                Some(')') if closes > opens => end -= 1,
                _ => break,
            }
        }
        if end > start + 8 && forge::https_host(&text[start..end]).is_some() {
            found.push((start, end));
        }
        from = from.max(end);
    }
    found
}

/// The description with nothing in it that can be pressed or fetched but what may be: see the module's words. `host` is the origin's.
pub fn sanitize(source: &str, host: &str) -> String {
    let opts = options();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut events = TextMergeWithOffset::new(Parser::new_ext(source, opts).into_offset_iter());
    let (mut skip_to, mut links, mut code_blocks) = (0usize, 0usize, 0usize);
    while let Some((event, range)) = events.next() {
        if range.start < skip_to {
            continue;
        }
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                if open_rule(&dest_url, host) == Link::Refused {
                    let text = inner_text(&mut events);
                    let shown = if dest_url.is_empty() { escaped(&text) } else { format!("{} ({})", escaped(&text), code(&dest_url)) };
                    skip_to = range.end;
                    edits.push((range, shown));
                } else {
                    links += 1;
                }
            }
            Event::End(TagEnd::Link) => links = links.saturating_sub(1),
            Event::Start(Tag::Image { dest_url, .. }) => {
                let alt = inner_text(&mut events);
                let shown = match (alt.trim().is_empty(), dest_url.is_empty()) {
                    (true, true) => "Image".to_owned(),
                    (true, false) => format!("Image ({})", code(&dest_url)),
                    (false, true) => format!("Image: {}", escaped(&alt)),
                    (false, false) => format!("Image: {} ({})", escaped(&alt), code(&dest_url)),
                };
                skip_to = range.end;
                edits.push((range, shown));
            }
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) => code_blocks += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock) => code_blocks = code_blocks.saturating_sub(1),
            // Plain text only where the source is the text itself (an escape or an entity is not touched).
            Event::Text(text) if links == 0 && code_blocks == 0 && source.get(range.clone()) == Some(&*text) => {
                for (a, b) in bare_addresses(&text) {
                    edits.push((range.start + a..range.start + b, format!("<{}>", &text[a..b])));
                }
            }
            _ => {}
        }
    }
    if edits.is_empty() {
        return source.to_owned();
    }
    edits.sort_by_key(|(r, _)| r.start);
    let (mut out, mut at) = (String::with_capacity(source.len() + 64), 0);
    for (range, shown) in edits {
        if range.start < at {
            continue;
        }
        out.push_str(&source[at..range.start]);
        out.push_str(&shown);
        at = range.end;
    }
    out.push_str(&source[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sanitizer_leaves_a_safe_link_makes_a_bare_https_address_a_link_and_everything_else_text() {
        let s = |src: &str| sanitize(src, "gitlab.com");
        // What stays as it is.
        for same in [
            "plain words",
            "[the notes](https://gitlab.com/acme/rundr/-/wikis/home)",
            "[elsewhere](https://example.com/a?b=c#d)",
            "<https://example.com/x>",
            "`https://example.com/in-code`",
            "```\nhttps://example.com/in-a-fence\n```",
            "# A heading\n\n- [x] done\n- [ ] not\n\n| a | b |\n| - | - |\n| 1 | 2 |\n",
            "an http://example.com address stays plain text",
        ] {
            assert_eq!(s(same), same, "{same:?}");
        }
        // A link whose address may not be opened is its text, with the address after it as code: it is not a link any more.
        assert_eq!(s("[a script](javascript:alert(1))"), "a script (`javascript:alert(1)`)");
        assert_eq!(s("[a file](file:///etc/passwd) and [web](http://example.com/x)"), "a file (`file:///etc/passwd`) and web (`http://example.com/x`)");
        assert_eq!(s("[mail](mailto:a@b.example) [rel](/issues/3) [anchor](#top)"), "mail (`mailto:a@b.example`) rel (`/issues/3`) anchor (`#top`)");
        assert_eq!(s("<javascript:alert(1)>"), "javascript:alert\\(1\\) (`javascript:alert(1)`)");
        assert_eq!(s("[**bold** *and* `code`](ftp://x.example/f)"), "bold and code (`ftp://x.example/f`)", "what is inside the text is read as the text it is");
        assert_eq!(s("[a *star](ftp://x)"), "a \\*star (`ftp://x`)", "and a character that means something is escaped, not obeyed");
        // An image is its alt text and its address.
        assert_eq!(s("![a diagram](https://example.com/d.png)"), "Image: a diagram (`https://example.com/d.png`)");
        assert_eq!(s("![](https://example.com/d.png)"), "Image (`https://example.com/d.png`)");
        assert_eq!(s("![only alt]()"), "Image: only alt");
        assert_eq!(s("![x](https://example.com/d.png \"a title\")"), "Image: x (`https://example.com/d.png`)");
        assert_eq!(s("a ![b](data:image/png;base64,AAAA) c"), "a Image: b (`data:image/png;base64,AAAA`) c");
        assert_eq!(s("[![build](https://ci.example/badge.svg)](https://gitlab.com/acme/rundr)"), "[Image: build (`https://ci.example/badge.svg`)](https://gitlab.com/acme/rundr)", "an image in a link that may be opened leaves the link");
        assert_eq!(s("[![build](https://ci.example/badge.svg)](javascript:alert(1))"), "build (`javascript:alert(1)`)", "the link is not opened and its picture is not wanted");
        // An address with a backtick in it is fenced by more backticks.
        assert!(s("[x](ftp://a`b)").contains("``ftp://a`b``"), "{}", s("[x](ftp://a`b)"));
        // A bare https address is made a link (the kit links none by itself here), without the punctuation that ends a sentence.
        assert_eq!(s("see https://example.com/a."), "see <https://example.com/a>.");
        assert_eq!(s("(https://example.com/a)"), "(<https://example.com/a>)");
        assert_eq!(s("https://example.com/a_b_c, https://example.org/d!"), "<https://example.com/a_b_c>, <https://example.org/d>!");
        assert_eq!(s("https://example.com/x_(y)"), "<https://example.com/x_(y)>", "a bracket that closes one that opened stays");
        assert_eq!(s("xhttps://example.com/a"), "xhttps://example.com/a", "an address starts a word");
        assert_eq!(s("https://user@example.com/a"), "https://user@example.com/a", "an address with a user part is not made a link");
        assert_eq!(s("**https://example.com/a**"), "**<https://example.com/a>**");
        // The result is as safe as it can be made: doing it again changes nothing.
        for src in ["[a](javascript:x) ![b](https://c.example/d.png) https://e.example/f", "see [x](http://y.example) and <https://z.example>"] {
            assert_eq!(s(&s(src)), s(src), "{src:?}");
        }
    }

    #[test]
    fn a_links_words_are_everything_that_is_drawn_of_it_and_the_first_link_that_says_something_else_decides() {
        let words = |src: &str, url: &str| link_text(src, url);
        // Two links to one address: the one whose words are not the address is the one asked about, whatever the order.
        assert_eq!(words("[https://b](https://b) and [the docs](https://b)", "https://b"), "the docs");
        assert_eq!(words("[the docs](https://b) and [https://b](https://b)", "https://b"), "the docs");
        // Words that hold the address in markup are not the address.
        assert_eq!(words("[**https://a**](https://b)", "https://b"), "https://a");
        assert_eq!(words("[`https://a`](https://b)", "https://b"), "https://a");
        // A reference-style link is the words of the reference.
        assert_eq!(words("[https://a][r]\n\n[r]: https://b\n", "https://b"), "https://a");
        // Raw HTML in the words is drawn as text, so it is part of them: `<b>https://b` is not `https://b`.
        assert_eq!(words("[<b>https://b](https://b)", "https://b"), "<b>https://b");
        assert_eq!(words("[https://b<br>](https://b)", "https://b"), "https://b<br>");
        // A link whose words are its address says so (it is not asked about); a line break in the words is a space.
        assert_eq!(words("[https://b](https://b)", "https://b"), "https://b");
        assert_eq!(words("<https://b>", "https://b"), "https://b");
        assert_eq!(words("[a\nb](https://b)", "https://b"), "a b");
        // An address that is in no link has no words at all (empty is never the address).
        assert_eq!(words("see https://b and [other](https://c)", "https://b"), "");
        assert_eq!(words("", "https://b"), "");
    }

    #[test]
    fn only_https_may_be_opened_and_the_origins_own_host_is_told_apart() {
        for (url, rule) in [
            ("https://gitlab.com/acme/rundr/-/jobs/4", Link::Origin),
            ("HTTPS://GitLab.com/a", Link::Origin),
            ("https://example.com/a", Link::Https),
            ("https://gitlab.com.evil.example/a", Link::Https),
            ("http://gitlab.com/a", Link::Refused),
            ("javascript:alert(1)", Link::Refused),
            ("file:///etc/passwd", Link::Refused),
            ("ftp://example.com/a", Link::Refused),
            ("//example.com/a", Link::Refused),
            ("/issues/3", Link::Refused),
            ("https://user@example.com/a", Link::Refused),
            ("https://example.com/a b", Link::Refused),
            ("", Link::Refused),
        ] {
            assert_eq!(open_rule(url, "gitlab.com"), rule, "{url:?}");
        }
    }
}
