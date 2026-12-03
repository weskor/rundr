//! What a file is, by its name: how the pane reads it and what it can show it as. The name decides before a byte is read (a `.png` is read as a picture and
//! never as text, a `.csv` as text and a table), and the bytes then decide the rest (a NUL makes any of them binary).
//!
//! | kind | reads as | shows as |
//! |---|---|---|
//! | `md`, `markdown` | text | **Source** (code view) or **Preview** (the kit's Markdown, Mermaid fences drawn) |
//! | `csv`, `tsv` | text | **Source** or **Preview** (a table: header row, virtual rows; up to [`ROWS`] rows and 1 MiB) |
//! | `svg` | text | **Source** or **Preview** (a picture on its stage) |
//! | `png`, `jpg`, `gif`, `webp`, `bmp`, `ico` | bytes | a picture on its stage (a GIF shows its first frame); no source |
//! | `json` and everything else | text | Source only (the code view's own highlighting; OpenCode has no folding view for JSON) |

/// The most rows a table shows, header included (the code view's data model's own limit); past it the table says how many there are.
pub const ROWS: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Markdown,
    Svg,
    Image,
    /// A table, by the delimiter of its fields.
    Table(char),
}

/// The lower-cased extension of a path's last name, if it has one that is not the whole name (`.env` has none).
fn extension(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| ext.to_ascii_lowercase())
}

pub fn of(path: &str) -> Kind {
    match extension(path).as_deref() {
        Some("md" | "markdown") => Kind::Markdown,
        Some("svg") => Kind::Svg,
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico") => Kind::Image,
        Some("csv") => Kind::Table(','),
        Some("tsv") => Kind::Table('\t'),
        _ => Kind::Text,
    }
}

impl Kind {
    /// Whether the file has a second look besides its source: the Source | Preview switch.
    pub fn has_preview(self) -> bool {
        matches!(self, Kind::Markdown | Kind::Svg | Kind::Table(_))
    }

    /// Whether the file is read as text (a picture is read as bytes).
    pub fn is_text(self) -> bool {
        !matches!(self, Kind::Image)
    }

    /// The most bytes of the file that are read.
    pub fn cap(self) -> usize {
        match self {
            Kind::Image => super::safe::IMAGE_CAP,
            _ => super::safe::TEXT_CAP,
        }
    }
}

/// Which way a file with two is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Source,
    Preview,
}

impl Mode {
    pub fn other(self) -> Mode {
        match self {
            Mode::Source => Mode::Preview,
            Mode::Preview => Mode::Source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_says_what_a_file_is() {
        for (path, kind) in [
            ("README.md", Kind::Markdown),
            ("docs/Notes.MARKDOWN", Kind::Markdown),
            ("a/b.png", Kind::Image),
            ("photo.JPEG", Kind::Image),
            ("anim.gif", Kind::Image),
            ("x.webp", Kind::Image),
            ("logo.svg", Kind::Svg),
            ("data.csv", Kind::Table(',')),
            ("data.tsv", Kind::Table('\t')),
            ("main.rs", Kind::Text),
            ("config.json", Kind::Text),
            (".env", Kind::Text),
            ("Makefile", Kind::Text),
            (".md", Kind::Text),
            ("dir.md/file", Kind::Text),
        ] {
            assert_eq!(of(path), kind, "{path}");
        }
        assert!(Kind::Markdown.has_preview() && Kind::Svg.has_preview() && Kind::Table(',').has_preview());
        assert!(!Kind::Text.has_preview() && !Kind::Image.has_preview(), "JSON and pictures have one look");
        assert!(Kind::Svg.is_text() && !Kind::Image.is_text());
    }
}
