//! The scenes of the Files pane (`files-*`): a window over a folder that is really on the scene's disk (under its `RUNDR_HOME`), made afresh for every run: a git
//! repository with a commit and some changes on top of it (a changed file, a new one, a deleted one, untracked ones), a README with a diagram, a table, a
//! picture, a vector picture, a JSON file, a binary file, a file over the limit, a link that leaves the folder and a named pipe. The reads run at once (a scene has no
//! workers to wait for), polling is off, and a script that wants the disk looked at again says `files.refresh`.

use crate::kind::Mode;
use crate::{FilesHost, FilesPane, FilesUi, files_find_changed, files_find_open, files_filter_changed, files_goto_open, files_jump_open, files_ask_open, files_ensure_index, files_open_path, files_refresh_now, open_files};
use opencode_code_view::FileLineSelection;
use rundr_core::model::Tab;
use rundr_kernel::host::SceneHost;
use rune::Tx;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the scene's first terminal shows.
const TESTS: &str = "\x1b[1m$ cargo test -p rundr\x1b[0m\r\n   Compiling rundr v0.0.0\r\n    Finished `test` profile in 4.2s\r\n     Running unittests src/main.rs\r\n\r\nrunning 38 tests\r\ntest agents::arrange ... \x1b[32mok\x1b[0m\r\ntest keys::defaults ... \x1b[32mok\x1b[0m\r\ntest palette::score ... \x1b[32mok\x1b[0m\r\ntest theme::status ... \x1b[32mok\x1b[0m\r\n\r\ntest result: \x1b[32mok\x1b[0m. 38 passed; 0 failed\r\n\x1b[1m$\x1b[0m ";

/// The folder of the scene's space, made afresh.
fn fixture() -> PathBuf {
    let base = rundr_settings::home_dir().join("files");
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("rundr-demo");
    let _ = std::fs::create_dir_all(&root);
    write_all(&root);
    git_history(&root);
    root
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

fn put_bytes(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, bytes);
}

const README: &str = "# rundr demo\n\nA small project to read in the **Files** pane. The [architecture notes](docs/architecture.md) say how the parts fit, the [site](https://example.com/rundr) says why.\n\n![the logo](assets/logo.png)\n\n## What is here\n\n| Folder | What it holds |\n| --- | --- |\n| `src` | the crate |\n| `docs` | notes and a diagram |\n| `data` | tables to read |\n\n- [x] a tree that reads one folder at a time\n- [x] tabs, with a preview tab\n- [ ] watching the disk\n\n> Reading never writes.\n\n```rust\nfn main() {\n    println!(\"{}\", rundr_demo::greeting());\n}\n```\n\n```mermaid\nflowchart LR\n  Tree[Tree] --> File[File tab]\n  File --> Source[Source]\n  File --> Preview[Preview]\n```\n";

const ARCHITECTURE: &str = "# Architecture\n\nThe pane reads, the disk decides.\n\n```mermaid\nflowchart TD\n  Disk[(Disk)] --> Read[Read on a worker]\n  Read --> Tab[Tab]\n  Tab --> View[Code view]\n  Tab --> Preview[Preview]\n  Disk --> Poll[Poll every 2 s]\n  Poll --> Chip[Changed on disk]\n```\n\nSee also [the notes](notes.md).\n";

const MAIN_RS: &str = "//! The demo's entry point.\n\nuse rundr_demo::{greeting, parse};\nuse std::env;\n\n/// Where the demo reads its settings from: the first argument, else `demo.toml` in the working folder, else nothing at all and the defaults of every key, which are listed in the docs folder under the notes.\nconst SETTINGS: &str = \"demo.toml\";\n\nfn main() {\n    let path = env::args().nth(1).unwrap_or_else(|| SETTINGS.to_owned());\n    let text = std::fs::read_to_string(&path).unwrap_or_default();\n    match parse(&text) {\n        Ok(map) => {\n            for (key, value) in map {\n                println!(\"{key} = {value}\");\n            }\n        }\n        Err(why) => eprintln!(\"{path}: {why}\"),\n    }\n    println!(\"{}\", greeting());\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn the_greeting_is_polite() {\n        assert!(greeting().contains(\"hello\"));\n    }\n}\n";

const MAIN_RS_EDITED: &str = "//! The demo's entry point.\n\nuse rundr_demo::{greeting, parse};\nuse std::env;\n\n/// Where the demo reads its settings from: the first argument, else `demo.toml` in the working folder, else nothing at all and the defaults of every key, which are listed in the docs folder under the notes.\nconst SETTINGS: &str = \"demo.toml\";\n\nfn main() {\n    let path = env::args().nth(1).unwrap_or_else(|| SETTINGS.to_owned());\n    let text = std::fs::read_to_string(&path).unwrap_or_default();\n    match parse(&text) {\n        Ok(map) => {\n            for (key, value) in map {\n                println!(\"{key} = {value}\");\n            }\n        }\n        Err(why) => eprintln!(\"{path}: {why}\"),\n    }\n    // Greet last, so the settings are above it.\n    println!(\"{}\", greeting());\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn the_greeting_is_polite() {\n        assert!(greeting().contains(\"hello\"));\n    }\n}\n";

const LIB_RS: &str = "//! A greeting and a settings parser.\n\nuse std::collections::BTreeMap;\n\npub mod parse;\n\npub use parse::parse;\n\n/// What the demo says.\npub fn greeting() -> String {\n    \"hello from the demo\".to_owned()\n}\n\n/// The keys of a settings file, sorted.\npub fn keys(map: &BTreeMap<String, String>) -> Vec<&str> {\n    map.keys().map(String::as_str).collect()\n}\n";

const PARSE_RS: &str = "//! `key = value` lines.\n\nuse std::collections::BTreeMap;\n\n/// Reads `key = value` lines; blank lines and `#` comments are skipped, a line with no `=` is an error that names it.\npub fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {\n    let mut map = BTreeMap::new();\n    for (n, line) in text.lines().enumerate() {\n        let line = line.trim();\n        if line.is_empty() || line.starts_with('#') {\n            continue;\n        }\n        let (key, value) = line.split_once('=').ok_or_else(|| format!(\"line {}: no `=` in {line:?}\", n + 1))?;\n        map.insert(key.trim().to_owned(), value.trim().to_owned());\n    }\n    Ok(map)\n}\n";

const VIEW_RS: &str = "//! Drawing.\n\npub fn draw(rows: usize) -> String {\n    (0..rows).map(|r| format!(\"row {r}\\n\")).collect()\n}\n";

const OLD_RS: &str = "//! Replaced by `parse`.\npub fn old(text: &str) -> usize {\n    text.lines().count()\n}\n";

const PACKAGE_JSON: &str = "{\n  \"name\": \"rundr-demo\",\n  \"version\": \"0.3.1\",\n  \"private\": true,\n  \"scripts\": {\n    \"build\": \"cargo build\",\n    \"test\": \"cargo test --all\"\n  },\n  \"keywords\": [\"files\", \"tree\", \"preview\"],\n  \"nested\": { \"a\": [1, 2, 3], \"b\": null, \"c\": true }\n}\n";

const DIAGRAM_SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"320\" height=\"180\" viewBox=\"0 0 320 180\"><rect width=\"320\" height=\"180\" rx=\"12\" fill=\"#1d4ed8\" fill-opacity=\"0.12\"/><rect x=\"24\" y=\"24\" width=\"112\" height=\"48\" rx=\"8\" fill=\"#2563eb\"/><rect x=\"184\" y=\"24\" width=\"112\" height=\"48\" rx=\"8\" fill=\"#0f766e\"/><rect x=\"104\" y=\"108\" width=\"112\" height=\"48\" rx=\"8\" fill=\"#b45309\"/><path d=\"M80 72 L160 108 M240 72 L160 108\" stroke=\"#475569\" stroke-width=\"3\" fill=\"none\"/></svg>\n";

fn csv() -> String {
    let langs = ["Rust", "Go", "TypeScript", "Python", "Zig", "C"];
    let mut out = String::from("id,name,language,stars,note\n");
    for i in 1..=60u32 {
        let lang = langs[(i as usize * 7) % langs.len()];
        let note = if i % 9 == 0 { "\"commas, and \"\"quotes\"\"\"" } else { "plain" };
        out.push_str(&format!("{i},project-{i:02},{lang},{},{note}\n", (i * 137) % 9000));
    }
    out
}

fn tsv() -> String {
    let mut out = String::from("step\tmeaning\tseconds\n");
    for (i, word) in ["read", "parse", "draw", "wait", "copy", "close"].iter().enumerate() {
        out.push_str(&format!("{}\t{word}\t{:.2}\n", i + 1, 0.25 * (i as f32 + 1.0)));
    }
    out
}

/// A PNG of `w` x `h` RGBA pixels, uncompressed (stored deflate blocks): enough for a picture to look at, and no encoder crate in the app.
fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc32(&body).to_be_bytes());
    }
    let mut raw = Vec::new();
    for row in rgba.chunks((w * 4) as usize) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend(*block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut head = Vec::new();
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A round badge on nothing: a gradient disc with a lighter square in it, transparent around.
fn logo() -> Vec<u8> {
    let (w, h) = (160u32, 96u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 - 80.0, y as f32 - 48.0);
            let d = (dx * dx + dy * dy).sqrt();
            let pixel = if d <= 44.0 {
                let t = y as f32 / h as f32;
                if dx.abs() < 14.0 && dy.abs() < 14.0 { [250, 250, 245, 255] } else { [(40.0 + 160.0 * t) as u8, (90.0 + 60.0 * t) as u8, 220, 255] }
            } else if d <= 46.0 {
                [30, 41, 59, 160]
            } else {
                [0, 0, 0, 0]
            };
            px.extend(pixel);
        }
    }
    png(w, h, &px)
}

fn write_all(root: &Path) {
    put(root, ".gitignore", "target/\n*.log\n");
    put(root, ".env", "DEMO_KEY=not-a-secret\n");
    put(root, "Cargo.toml", "[package]\nname = \"rundr-demo\"\nversion = \"0.3.1\"\nedition = \"2024\"\n\n[dependencies]\n");
    put(root, "LICENSE", "MIT License\n\nCopyright (c) the demo\n");
    put(root, "README.md", README);
    put(root, "docs/architecture.md", ARCHITECTURE);
    put(root, "docs/notes.md", "# Notes\n\n- the tree reads one folder at a time\n- a file is read once, up to 2 MB\n");
    put(root, "src/main.rs", MAIN_RS);
    put(root, "src/lib.rs", LIB_RS);
    put(root, "src/parse.rs", PARSE_RS);
    put(root, "src/old.rs", OLD_RS);
    put(root, "data/results.csv", &csv());
    put(root, "data/steps.tsv", &tsv());
    put(root, "data/package.json", PACKAGE_JSON);
    put_bytes(root, "assets/logo.png", &logo());
    put(root, "assets/diagram.svg", DIAGRAM_SVG);
    put_bytes(root, "assets/blob.bin", &(0..2048u32).map(|i| (i * 31 % 251) as u8).collect::<Vec<_>>());
    // Ignored by .gitignore: a build folder and a log.
    put(root, "target/debug/demo", "not a program\n");
    put(root, "run.log", "started\nstopped\n");
}

fn git(root: &Path, args: &[&str]) {
    let _ = Command::new("git")
        .current_dir(root)
        .args(["-c", "user.name=rundr", "-c", "user.email=rundr@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", "-c", "init.defaultBranch=main"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_DATE", "2026-01-05T10:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-05T10:00:00Z")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// One commit, then the changes the tree shows letters for: a changed file (M), a staged new one (A), a deleted one (D) and untracked ones (?).
fn git_history(root: &Path) {
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "the demo"]);
    put(root, "src/main.rs", MAIN_RS_EDITED);
    put(root, "docs/changelog.md", "# Changelog\n\n- 0.3.1: the tree\n");
    git(root, &["add", "docs/changelog.md"]);
    let _ = std::fs::remove_file(root.join("src/old.rs"));
    put(root, "src/ui/view.rs", VIEW_RS);
    put(root, "src/ui/mod.rs", "pub mod view;\n");
    put(root, "scratch.txt", "to do: the watcher\n");
}

/// What the scene opens its window over: the demo's space with its folder, a second space on another machine, the pane open in front of the first.
fn start<H: Scene>(s: &mut H, expanded: &[&str]) -> PathBuf {
    start_with(s, expanded, |_| {})
}

/// [`start`] with the settings the person would have changed first (the pane is made reading them).
fn start_with<H: Scene>(s: &mut H, expanded: &[&str], tweak: impl FnOnce(&mut rundr_settings::Settings)) -> PathBuf {
    let root = fixture();
    let folder = root.to_string_lossy().into_owned();
    s.scene_base();
    tweak(s.settings_mut());
    s.scene_listing(
        json!([
            { "address": "t1", "argv": ["/bin/zsh"], "title": "rundr", "state": "live", "status": "idle" },
            { "address": "t3", "argv": ["/bin/zsh"], "title": "herdr-core", "state": "live", "status": "idle" },
        ]),
    );
    s.model_mut().add_space("sp1", "rundr-demo", &folder, Tab::new("tab1", "main", "p1", "t1"));
    s.model_mut().add_space("sp2", "herdr-core", "/work/herdr-core", Tab::new("tab3", "main", "p3", "t3"));
    s.scene_repo("t1", &folder, &folder, "main");
    s.scene_cwd("t1", &folder);
    s.scene_screen("p1", "t1", TESTS);
    s.set_active_space("sp1");
    s.files_mut().inline = true;
    s.ui_files_mut().insert("sp1".into(), FilesUi { open: true, front: true, expanded: expanded.iter().map(|e| (*e).to_owned()).collect(), ..Default::default() });
    let mut tx = Tx::default();
    if let Err(why) = open_files(s, None, &mut tx) {
        tracing::warn!("files scene: {why}");
    }
    root
}

fn open<H: Scene>(s: &mut H, path: &str, pin: bool) {
    let mut tx = Tx::default();
    if let Err(why) = files_open_path(s, "sp1", path, None, pin, false, &mut tx) {
        tracing::warn!("files scene: {why}");
    }
}

fn pane<H: Scene>(s: &mut H) -> &mut FilesPane {
    s.files_mut().panes.get_mut("sp1").expect("the scene opened the pane")
}

fn tab<H: Scene>(s: &mut H) -> &mut crate::tabs::Tab {
    pane(s).tabs.shown_mut().expect("the scene opened a file")
}

fn mode<H: Scene>(s: &mut H, mode: Mode) {
    tab(s).mode = mode;
}

const SRC: &[&str] = &["src", "docs"];

/// The tree alone: no file open, a few folders open, git's letters and the dots on the folders that hold changes.
pub fn tree<H: Scene>(s: &mut H) {
    start(s, SRC);
}

/// A source file with lines 12 to 14 selected, the tree beside it showing where it is.
pub fn code<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/main.rs", true);
    let t = tab(s);
    t.doc.set_mark(Some(12));
    t.doc.set_selection(Some(FileLineSelection { start: 12, end: 14 }));
}

/// The same file, wrapped.
pub fn code_wrap<H: Scene>(s: &mut H) {
    start_with(s, SRC, |st| st.files_wrap = true);
    open(s, "src/main.rs", true);
}

/// Find in the open file, with its matches counted.
pub fn find<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/parse.rs", true);
    let mut tx = Tx::default();
    files_find_open(s, "sp1", &mut tx);
    let t = tab(s);
    t.doc.find_input.text = "line".to_owned();
    files_find_changed(s, "sp1", &mut tx);
}

/// The go-to-line field.
pub fn goto<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/parse.rs", true);
    let mut tx = Tx::default();
    files_goto_open(s, "sp1", &mut tx);
    pane(s).goto = rune::TextEdit::new("9");
}

/// The README as a page: headings, a table, a task list, a picture that is only a link, a diagram.
pub fn markdown<H: Scene>(s: &mut H) {
    start(s, &[]);
    open(s, "README.md", true);
}

/// The same file as source.
pub fn markdown_source<H: Scene>(s: &mut H) {
    markdown(s);
    mode(s, Mode::Source);
}

/// A Markdown file that is mostly a diagram.
pub fn mermaid<H: Scene>(s: &mut H) {
    start(s, &["docs"]);
    open(s, "docs/architecture.md", true);
}

/// A picture on its stage over a checkerboard.
pub fn image<H: Scene>(s: &mut H) {
    start(s, &["assets"]);
    open(s, "assets/logo.png", true);
}

/// A vector picture, as a picture.
pub fn svg<H: Scene>(s: &mut H) {
    start(s, &["assets"]);
    open(s, "assets/diagram.svg", true);
}

/// A vector picture, as source.
pub fn svg_source<H: Scene>(s: &mut H) {
    svg(s);
    mode(s, Mode::Source);
}

/// A CSV file as a table: a sticky header, rows, a quoted cell.
pub fn csv_table<H: Scene>(s: &mut H) {
    start(s, &["data"]);
    open(s, "data/results.csv", true);
}

/// The same as source.
pub fn csv_source<H: Scene>(s: &mut H) {
    csv_table(s);
    mode(s, Mode::Source);
}

/// A TSV file as a table.
pub fn tsv_table<H: Scene>(s: &mut H) {
    start(s, &["data"]);
    open(s, "data/steps.tsv", true);
}

/// JSON: its source only, and no switch.
pub fn json_file<H: Scene>(s: &mut H) {
    start(s, &["data"]);
    open(s, "data/package.json", true);
}

/// Several tabs: a Markdown page, two kept sources and, in italics, the preview tab the next press replaces.
pub fn tabs<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "README.md", true);
    open(s, "src/main.rs", true);
    open(s, "src/parse.rs", true);
    open(s, "src/lib.rs", false);
}

/// A binary file: one line.
pub fn binary<H: Scene>(s: &mut H) {
    start(s, &["assets"]);
    open(s, "assets/blob.bin", true);
}

/// A file over the limit: one line.
pub fn large<H: Scene>(s: &mut H) {
    let root = start(s, &["data"]);
    let big: Vec<u8> = (0..(3 * 1024 * 1024)).map(|i: u32| if i % 61 == 60 { b'\n' } else { b'a' + (i % 26) as u8 }).collect();
    put_bytes(&root, "data/huge.txt", &big);
    let mut tx = Tx::default();
    files_refresh_now(s, "sp1", 0.0, &mut tx);
    open(s, "data/huge.txt", true);
}

/// A file that is not there (`src/old.rs` was deleted after the commit): one line.
pub fn deleted<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/old.rs", true);
}

/// A file that was there and is gone from the disk while it is open: what was read stays, and the chip says so.
pub fn gone<H: Scene>(s: &mut H) {
    let root = start(s, SRC);
    open(s, "scratch.txt", true);
    let _ = std::fs::remove_file(root.join("scratch.txt"));
    let mut tx = Tx::default();
    files_refresh_now(s, "sp1", 0.0, &mut tx);
}

/// A file changed on disk while the reader is well down it: the chip offers the new text.
pub fn changed<H: Scene>(s: &mut H) {
    let root = start(s, SRC);
    open(s, "src/parse.rs", true);
    tab(s).scroll.set([300.0, 900.0]);
    let mut text = PARSE_RS.to_owned();
    text.push_str("\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn blank_lines_are_skipped() {\n        assert!(super::parse(\"\\n\\n\").unwrap().is_empty());\n    }\n}\n");
    put(&root, "src/parse.rs", &text);
    let mut tx = Tx::default();
    files_refresh_now(s, "sp1", 0.0, &mut tx);
}

/// A reading that has not landed yet.
pub fn loading<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/lib.rs", true);
    tab(s).body = crate::tabs::Body::Loading;
}

/// A link that leaves the folder: nothing of it is read before the question is answered.
pub fn outside<H: Scene>(s: &mut H) {
    let root = start(s, &[]);
    let outside = root.parent().map(|p| p.join("outside.txt")).unwrap_or_default();
    let _ = std::fs::write(&outside, "kept outside the folder\n");
    let _ = std::os::unix::fs::symlink("../outside.txt", root.join("notes-link.txt"));
    let mut tx = Tx::default();
    files_refresh_now(s, "sp1", 0.0, &mut tx);
    open(s, "notes-link.txt", true);
}

/// A named pipe: refused with its reason, never opened.
pub fn special<H: Scene>(s: &mut H) {
    let root = start(s, &[]);
    let _ = Command::new("mkfifo").arg(root.join("pipe")).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let mut tx = Tx::default();
    files_refresh_now(s, "sp1", 0.0, &mut tx);
    open(s, "pipe", true);
}

/// The tree's filter, narrowed to what has "ma" in its name.
pub fn filter<H: Scene>(s: &mut H) {
    start(s, &[]);
    let mut tx = Tx::default();
    files_ensure_index(s, "sp1", &mut tx);
    pane(s).filter = rune::TextEdit::new("ma");
    files_filter_changed(s, "sp1", &mut tx);
}

/// The ignored files and the dotfiles, shown dim.
pub fn ignored<H: Scene>(s: &mut H) {
    start_with(s, &["target"], |st| (st.files_show_ignored, st.files_show_hidden) = (true, true));
}

/// The tree's funnel menu.
pub fn funnel<H: Scene>(s: &mut H) {
    start(s, SRC);
    crate::treeview::open_in_scene(s, "sp1");
}

/// The file jump over the pane.
pub fn jump<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/main.rs", true);
    let mut tx = Tx::default();
    files_jump_open(s, "sp1", &mut tx);
}

/// The agent prompt for the selected lines.
pub fn ask<H: Scene>(s: &mut H) {
    code(s);
    let mut tx = Tx::default();
    files_ask_open(s, "sp1", &mut tx);
}

/// The tab's menu.
pub fn tab_menu<H: Scene>(s: &mut H) {
    tabs(s);
    let mut tx = Tx::default();
    crate::menu::tab(s, "sp1", "src/main.rs", [300.0, 70.0], &mut tx);
}

/// A tree row's menu.
pub fn row_menu<H: Scene>(s: &mut H) {
    start(s, SRC);
    open(s, "src/main.rs", true);
    let mut tx = Tx::default();
    crate::menu::tree_row(s, "src/parse.rs", [120.0, 200.0], &mut tx);
}

/// A line's menu.
pub fn line_menu<H: Scene>(s: &mut H) {
    code(s);
    let mut tx = Tx::default();
    crate::menu::code_line(s, "sp1", Some(13), [700.0, 300.0], &mut tx);
}

/// The pane in a space on another machine: its entries are there and off, with the reason.
pub fn remote<H: Scene>(s: &mut H) {
    start(s, &[]);
    s.set_active_space("sp2");
    if let Some(space) = s.model_mut().space_mut("sp2") {
        space.machine = Some("vps".into());
    }
    s.ui_files_mut().remove("sp2");
}


/// What a scene of the pane needs of the window.
pub trait Scene: FilesHost + SceneHost {}

impl<T: FilesHost + SceneHost> Scene for T {}
