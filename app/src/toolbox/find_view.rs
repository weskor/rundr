//! The "Search in files" dialog (`find_files`): an `opencode_ui::dialog::DialogSize::Large` dialog (680 wide, its top edge kept, as the Changes view's own dialogs are) whose surface and rows are
//! OpenCode's list look as the command palette's are (`views::palette`): a 36 pt search row with the three switches (Aa case, ab whole word, .* regular expression) at its end, a status line,
//! then the matches as a list: a file's head (its badge, its folder muted and its name in the medium weight, how many matches) over its matches at 32 pt, each the line number and the line with the
//! words that matched lit ([`hit_wash`]). The switches' chords are Ctrl+Alt+C, W and R (Cmd+Option on macOS), named in their tooltips: a bare Alt or Option letter types a character on many layouts.
//!
//! Elements a script finds: `find-dialog`, `find-input`, `find-case`, `find-word`, `find-regex`, `find-status`, `find-list`, `find-head-<n>`, `find-row-<n>` (a match; `n` counts the
//! heads too), `find-empty`, `find-searching`.

use super::find_files::{self, Find, Row, Run};
use crate::change::next::dialog::max_h;
use crate::change::next::dialogs::window;
use crate::change::next::files::{LIST_MAX, SEARCH_ROW};
use crate::open_in::menu::{InPane, Place};
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, List, Opt, SLOT};
use opencode_ui::popup::Menu;
use opencode_ui::widgets::{Fit, sized_modal};
use opencode_ui::style::{UI, UI_MED, UI_SMALL};
use rune::{Color, El, KeyEvent, Span, TextStyle, Tx, col, rich, row, text};
use rune_kit::Kit;

/// A match's line number and its text: the code's face at 12.
const CODE: TextStyle = TextStyle::new(12.0, 440.0).mono().lh(16.0);
/// The widths of the code's characters at 12: what a number column is counted in.
const ADVANCE: f32 = 7.2;

/// A switch at the search row's end: 24 pt, lit (`layer3`) while on; its tooltip names it and its chord (`find_files::switch_label`).
fn toggle(p: &Pal, key: &'static str, glyph: &'static str, tip: &str, letter: char, on: bool, press: fn(&mut Find)) -> El {
    let chord = find_files::switch_label(letter);
    let button = row()
        .key(key)
        .role("button")
        .label(tip.to_owned())
        .size(24.0, 24.0)
        .center().radius(crate::tokens::radius::CONTROL)
        .fill(if on { p.layer3 } else { Color::TRANSPARENT })
        .hover(p.hover)
        .press(p.pressed)
        .child(text(glyph.to_owned()).font(UI_MED).color(if on { p.text } else { p.icon_muted }).single_line())
        .on_press_tx(move |s: &mut Rundr, _tx: &mut Tx| {
            press(&mut s.toolbox.find);
            find_files::restart(s);
        });
    crate::views::tip(button, tip).shortcut_hint(chord.clone()).help_keys(crate::views::keycaps(&chord))
}

/// A file's head in the list.
fn head(p: &Pal, n: usize, path: &str, count: usize) -> El {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    row()
        .key(format!("find-head-{n}"))
        .w_full()
        .h(LIST.row_h)
        .pl(LIST.pad_l)
        .pr(LIST.pad_l)
        .gap(LIST.gap)
        .center_y()
        .label(format!("{path}, {count} {}", if count == 1 { "match" } else { "matches" }))
        .child(crate::icons::badge(path, SLOT, p.icon_muted).key("file-icon").a11y_hidden())
        .child(
            row()
                .key("path")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(0.0)
                .center_y()
                .children((!dir.is_empty()).then(|| text(dir.to_owned()).key("dir").font(UI).color(p.muted).shrink().min_w(0.0).truncate_head()))
                .child(text(name.to_owned()).key("name").font(UI_MED).color(p.text).single_line()),
        )
        .child(text(count.to_string()).key("count").font(UI_SMALL.lh(16.0)).color(p.muted).single_line())
}

/// How many characters of a line may come before its first match before the line is cut at the front, and how many stay.
const LEAD_MAX: usize = 40;
const LEAD_KEEP: usize = 24;

/// The line of a match without its leading blanks, and where the words are in what is left. A line whose first match is far along starts with "…" and
/// a few words before it, so the match is in what the row shows.
pub fn shown(text: &str, spans: &[std::ops::Range<usize>]) -> (String, Vec<std::ops::Range<usize>>) {
    let trimmed = text.trim_start();
    let cut = text.len() - trimmed.len();
    let trimmed = trimmed.trim_end();
    let mut spans: Vec<std::ops::Range<usize>> = spans.iter().filter(|s| s.end > cut && s.start < cut + trimmed.len()).map(|s| s.start.max(cut) - cut..s.end.min(cut + trimmed.len()) - cut).filter(|s| s.start < s.end).collect();
    let first = spans.iter().map(|s| s.start).min().unwrap_or(0);
    let before = trimmed.get(..first).map_or(0, |head| head.chars().count());
    if before <= LEAD_MAX {
        return (trimmed.to_owned(), spans);
    }
    let from = trimmed[..first].char_indices().rev().nth(LEAD_KEEP - 1).map_or(0, |(i, _)| i);
    const DOTS: &str = "\u{2026}";
    spans = spans.into_iter().filter(|s| s.end > from).map(|s| s.start.max(from) - from + DOTS.len()..s.end - from + DOTS.len()).collect();
    (format!("{DOTS}{}", &trimmed[from..]), spans)
}

/// What lies behind the words that matched: the theme's `warning` as a wash, the search-hit tint of the Changes view's own search (`search_bg` is a wash of `layer2`, which on
/// the dialog's `layer1` surface is the surface itself in the light themes: there the matched words were not lit at all).
pub fn hit_wash(p: &Pal) -> Color {
    p.warning.alpha(if p.dark { 0.34 } else { 0.42 })
}

/// One match: its line number and its line, the words lit. The lit row is the one the keys are on; a press opens it in the Files pane, a right press has the editor's rows.
fn hit_row(s: &Rundr, p: &Pal, at: usize, h: usize, lit: bool, number_w: f32) -> El {
    let find = &s.toolbox.find;
    let m = &find.hits[h];
    let (line, spans) = shown(&m.text, &m.spans);
    let spans: Vec<Span> = spans
        .iter()
        .map(|r| {
            let mut sp = Span::new(r.start, r.end).color(p.text);
            sp.bg = Some(hit_wash(p));
            sp
        })
        .collect();
    let preview = rich(line, spans).key("text").font(CODE).color(p.text).truncate().min_w(0.0).grow(1.0);
    let number = row().key("line-col").w(number_w).justify_end().child(text(m.line.to_string()).font(CODE).color(p.muted).single_line().key("line"));
    let opt = Opt::new(find_files::row_key(at), "").role("option").active(lit).lead(row().key("pad").w(SLOT).h(1.0)).after(number).after(preview);
    let menu_at = h;
    popover::option_tx::<Rundr>(
        p,
        LIST,
        opt,
        move |s: &mut Rundr, _tx: &mut Tx| {
            if let Some(i) = s.toolbox.find.listed().iter().position(|x| *x == h) {
                s.toolbox.find.active = i;
            }
        },
        move |s: &mut Rundr, tx: &mut Tx| find_files::open_hit(s, h, tx),
    )
    .fill(if lit { p.row_active } else { Color::TRANSPARENT })
    .label(format!("{} line {}: {}", m.path, m.line, m.text.trim()))
    .on_secondary_press(move |s: &mut Rundr, press, tx: &mut Tx| menu(s, menu_at, [press.x, press.y], tx))
}

/// A right press on a match: Open in rundr, and the editor's rows (`open_in::menu`) for the file at its line.
fn menu(s: &mut Rundr, h: usize, at: [f32; 2], tx: &mut Tx) {
    let find = &s.toolbox.find;
    let Some(m) = find.hits.get(h) else { return };
    let abs = find.root.join(&m.path).to_string_lossy().into_owned();
    let place = Place::file(&abs, Some(m.line), Some(InPane { space: find.space.clone(), path: m.path.clone(), line: Some(m.line) }));
    let mut menu = Menu::new("Open in").min_width(260.0);
    if let Some(shown) = &place.shown {
        menu = menu.group(format!("{} \u{b7} {shown}", m.path.rsplit('/').next().unwrap_or(&m.path)));
    }
    let menu = crate::open_in::menu::add(s, menu, &place);
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let Some(id) = picked
            && crate::open_in::menu::pick(s, id, &place, tx)
        {
            find_files::close(s);
        }
    });
}

pub fn dialog(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let p: &'static Pal = crate::theme::pal(k.dark);
    let find = &s.toolbox.find;
    let refused = matches!(find.run, Run::Refused(_));
    let field = popover::search_field(p, "find-input", &find.query, "Search in files\u{2026}")
        .label("Search in files")
        .on_edit(|s: &mut Rundr| &mut s.toolbox.find.query)
        .on_input_change(|s: &mut Rundr, _tx: &mut Tx| find_files::restart(s))
        .on_input_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| find_files::key(s, ev, tx));
    let switches = vec![
        toggle(p, "find-case", "Aa", "Match case", 'c', find.case, |f| f.case = !f.case),
        toggle(p, "find-word", "ab", "Whole words", 'w', find.word, |f| f.word = !f.word),
        toggle(p, "find-regex", ".*", "Regular expression", 'r', find.regex, |f| f.regex = !f.regex),
    ];
    let ink = if matches!(find.run, Run::Failed(_)) { p.danger } else { p.muted };
    let status = row()
        .key("find-status")
        .w_full()
        .px(LIST.inset + LIST.pad_l)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .child(text(find.status()).font(UI_SMALL.lh(16.0)).color(ink).wrap().grow(1.0).min_w(0.0).key("find-status-text"));
    let digits = find.hits.iter().map(|m| m.line).max().map_or(1, |n| n.ilog10() + 1);
    let number_w = (digits as f32 * ADVANCE).ceil();
    let lit = find.listed().get(find.active).copied();
    let mut list = List::new("find-rows", LIST);
    for (at, r) in find.rows().into_iter().enumerate() {
        match r {
            Row::Head(g) => {
                let group = &find.groups[g];
                list.custom_header(p, format!("find-head-row-{g}"), head(p, g, &group.path, group.hits.len()), LIST.row_h);
            }
            Row::Hit(h) => list.row(hit_row(s, p, at, h, Some(h) == lit, number_w)),
        }
    }
    if find.hits.is_empty() {
        match &find.run {
            Run::Searching => list.other(row().key("find-searching").h(LIST.row_h).px(LIST.pad_l).gap(8.0).center_y().child(crate::views::spinner(k, 14.0)).child(text("Searching\u{2026}").font(UI).color(p.muted)), LIST.row_h),
            Run::Done(_) => list.other(row().key("find-empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text("Nothing found.").font(UI).color(p.muted).key("empty-text")), LIST.row_h),
            _ => {}
        }
    }
    let win = window(s);
    let max_h = max_h(DialogSize::Large, win[1]);
    // In a narrow window the dialog is a sheet from the bottom edge (`opencode_ui::sheet`, as the palette and the dialogs are): the list is as tall as the
    // sheet leaves (three quarters of the window, less its handle and foot, the search row and the status line).
    let narrow = crate::narrow::is(s);
    let list_h = if narrow { (win[1] * 0.75).min(win[1] - 16.0) - 40.0 - SEARCH_ROW - 32.0 } else { max_h - SEARCH_ROW - 32.0 };
    let body = if find.hits.is_empty() && !matches!(find.run, Run::Searching | Run::Done(_)) { None } else { Some(crate::scrolls::bar(p, list.build("find-list", list_h.clamp(LIST.row_h, LIST_MAX)))) };
    let content = col()
        .key("find-content")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "find-search", if refused { field.disabled(true) } else { field }, switches))
        .child(status)
        .children(body);
    if narrow {
        layer.extend(opencode_ui::sheet::sheet::<Rundr>(p, "find-sheet", false, 0.0, win[1], content, |s: &mut Rundr, _tx: &mut Tx| find_files::close(s)));
        return;
    }
    let surface = popover::surface::<Rundr>(p, LIST, "find-dialog", "Search in files")
        .role("dialog")
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, |s: &mut Rundr| find_files::close(s))
        .child(content);
    layer.extend(sized_modal("find", p, DialogSize::Large, Fit::Content, win, surface));
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn the_words_stay_lit_after_the_leading_blanks_and_the_end_are_cut() {
        let (text, spans) = shown("    let needle = needle;  ", &[8..14, 17..23]);
        assert_eq!((text.as_str(), spans.clone()), ("let needle = needle;", vec![4..10, 13..19]));
        assert_eq!(&text[spans[0].clone()], "needle");
        let blank = 0..2;
        let (_, none) = shown("   x", &[blank]);
        assert!(none.is_empty(), "a span that was only blanks is gone");
    }

    #[test]
    fn a_match_far_along_a_long_line_is_brought_into_view_with_a_leading_ellipsis() {
        let line = "A small project to read in the Files pane, and the architecture notes say how the parts fit.";
        let at = line.find("notes").unwrap();
        let word = at..at + 5;
        let (text, spans) = shown(line, &[word]);
        assert!(text.starts_with('\u{2026}') && text.ends_with("fit."), "{text}");
        assert_eq!(&text[spans[0].clone()], "notes");
        assert!(text.chars().take_while(|c| *c != 'n').count() < 40);
        let front = 8..13;
        let (short, spans) = shown("see the notes", &[front]);
        assert_eq!((short.as_str(), &short[spans[0].clone()]), ("see the notes", "notes"), "a match near the front leaves the line alone");
    }
}
