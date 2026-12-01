//! The second looks of a file (the Source | Preview switch): rendered Markdown (the kit's own, Mermaid fences drawn), a picture on its stage, a table.
//!
//! - **Markdown** is the kit's `Markdown` on OpenCode's type (`opencode_ui::style::markdown_style`) in a column at most 696 wide, under the rules the
//!   Overview's description has: nothing is fetched (an image is a link to the file it names, or its alt text), and a ```` ```mermaid ```` block is a diagram
//!   (`change::mermaid_view`, the caps of `change::mermaid`). A link that is a path in the folder opens in the pane (`files_md_link`), a link to the web is
//!   asked about first by the terminal links' question (`Rundr::files_confirm_link`), any other scheme is refused.
//! - **A picture** is on the kit's `Stage` (fit, a click for 100 %, the wheel with a modifier, a pinch, drag to pan), over a checkerboard so what is
//!   transparent reads as such; its size on disk and its dimensions are in the head, and the head's Fit and 100 % buttons set the zoom. An animated GIF or
//!   WebP is drawn by rune as it decodes: the first frame is what a still shows (`ImageCache::load` decodes every frame and plays only what is on screen).
//! - **A table** is OpenCode's own (`features/files/src/table_view.rs`, MIT, adapted): a sticky header row, 28 pt virtual rows, columns as wide as their
//!   widest cell (at most 40 characters), a copy button on the cell under the pointer, up to [`super::kind::ROWS`] rows of at most 1 MiB, then a note.

use super::kind::ROWS;
use super::tabs::{Body, Pic, Tab};
use super::FilesPane;
use crate::change::mermaid;
use crate::change::mermaid_view::{Home, Site};
use crate::state::Rundr;
use opencode_code_view::data::Table;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{CONTENT_W, UI, UI_MED, UI_SMALL, markdown_style};
use pulldown_cmark::{Event, Options, Parser, Tag, TextMergeWithOffset};
use rune::{El, GrowthSpec, ScrollSpec, SurfaceFit, Tx, canvas_with, col, el, icon, row, text};
use rune_kit::{Markdown, ScrollBar, Stage, StageZoom};
use rune_theme_opencode::icons as ic;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

pub fn build(s: &Rundr, pane: &FilesPane, p: &'static Pal, space: &str, tab: &Tab) -> El {
    match &tab.body {
        Body::Text => markdown(s, p, space, tab),
        Body::Table(t) => table(p, tab, t.clone()),
        Body::Picture(pic) => picture(s, pane, p, tab, pic),
        _ => el(),
    }
}

// ---- Markdown ----------------------------------------------------------------------------------------------------------------------------------

/// The text with what could fetch something taken out: every image becomes a link (to the file it names) with its alt text, or the alt text alone where it
/// names nothing. Nothing else is changed. The kit is never given a picture to load.
pub fn safe(source: &str) -> String {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut events = TextMergeWithOffset::new(Parser::new_ext(source, opts).into_offset_iter());
    let mut skip_to = 0;
    while let Some((event, range)) = events.next() {
        if range.start < skip_to {
            continue;
        }
        if let Event::Start(Tag::Image { dest_url, .. }) = event {
            let mut alt = String::new();
            let mut depth = 1;
            for (inner, _) in events.by_ref() {
                match inner {
                    Event::Start(_) => depth += 1,
                    Event::End(_) => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                    _ => {}
                }
            }
            let alt = if alt.trim().is_empty() { "Image".to_owned() } else { alt.replace(['[', ']'], "") };
            let shown = if dest_url.is_empty() { alt } else { format!("[{alt}](<{dest_url}>)") };
            skip_to = range.end;
            edits.push((range, shown));
        }
    }
    let mut out = source.to_owned();
    for (range, with) in edits.into_iter().rev() {
        out.replace_range(range, &with);
    }
    out
}

fn markdown(s: &Rundr, p: &'static Pal, space: &str, tab: &Tab) -> El {
    let width = CONTENT_W;
    let style = markdown_style(p, p.text, width);
    let source = safe(tab.doc.text());
    let source = mermaid::guard(&source).unwrap_or(source);
    let (link_space, link_path) = (space.to_owned(), tab.path.clone());
    let draw = |markdown: String, key: String| {
        let (sp, path) = (link_space.clone(), link_path.clone());
        Markdown::new(markdown)
            .style(style.clone())
            .autolink(false)
            .tasks_read_only()
            .selectable(true)
            .scroll_wide(true)
            .on_link_tx(move |s: &mut Rundr, url: &str, tx: &mut Tx| s.files_md_link(&sp, &path, url, tx))
            .link_help(|url| Some(url.to_owned()))
            .build(kit(p))
            .key(key)
    };
    let site = Site { panes: &tab.diagrams, home: Home::Files(tab.id), k: kit(p), style: style.clone(), space, scope: format!("files-{}", tab.id), width };
    let page = match site.flow(&source, |range, i| draw(source[range].to_owned(), format!("files-markdown-{i}"))) {
        Some(runs) => col().key("files-markdown").w_full().gap(12.0).children(runs),
        None => draw(source.clone(), "files-markdown".to_owned()),
    };
    let cell = tab.scroll.clone();
    let _ = s;
    col()
        .key(tab.scroll_key())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(p.bg_base)
        .scroll(ScrollSpec { stick_bottom: false })
        .on_scroll_offset(move |pos| cell.set([pos.offset[1], pos.max[1]]))
        .child(row().key("files-markdown-center").w_full().justify_center().px(24.0).pt(24.0).pb(120.0).child(col().w_full().max_w(width).child(page)))
        .scroll_bar_styled(opencode_ui::scroller::native_bar(p))
}

// ---- a picture ---------------------------------------------------------------------------------------------------------------------------------

/// The stage's zoom, for the stage's handlers: the shown tab's.
fn zoom_of(s: &mut Rundr) -> &mut StageZoom {
    let shown = s.files_front().map(str::to_owned).filter(|id| s.files.panes.get(id).is_some_and(|p| p.tabs.shown().is_some()));
    match shown {
        Some(id) => &mut s.files.panes.get_mut(&id).expect("checked").tabs.shown_mut().expect("checked").zoom,
        None => &mut s.files.none_zoom,
    }
}

/// A checkerboard of `a` and `b` squares as the shape of an area `size` big: the squares are 8 points, or larger where that would be more than a few
/// thousand of them (a picture zoomed a long way in).
fn checkerboard(size: [f32; 2], a: rune::Color, b: rune::Color) -> rune::Shape {
    let [w, h] = size;
    let mut shape = rune::Shape::new().rect([0.0, 0.0, w, h], a);
    if w <= 0.0 || h <= 0.0 {
        return shape;
    }
    let cell = (w * h / 6000.0).sqrt().max(8.0).ceil();
    let (cols, rows) = ((w / cell).ceil() as usize, (h / cell).ceil() as usize);
    for r in 0..rows {
        for c in (r % 2..cols).step_by(2) {
            let (x, y) = (c as f32 * cell, r as f32 * cell);
            shape = shape.rect([x, y, cell.min(w - x), cell.min(h - y)], b);
        }
    }
    shape
}

fn picture(s: &Rundr, pane: &FilesPane, p: &'static Pal, tab: &Tab, pic: &Pic) -> El {
    let _ = s;
    let k = kit(p);
    let natural = match pic.image.size() {
        Some([w, h]) if pic.svg => [w as f32 / 2.0, h as f32 / 2.0],
        Some([w, h]) => [w as f32, h as f32],
        None => [1.0, 1.0],
    };
    let size = pane.stage.get();
    let (light, dark) = (p.bg_base, p.layer2);
    let board = canvas_with(move |size, _scale| checkerboard(size, light, dark)).key("files-checker").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).a11y_hidden();
    let media = el().key("artifact-media").w_full().h_full().pixels_fit(pic.image.pixels(), SurfaceFit::Fill);
    let image = el().key("files-picture").label(format!("Picture: {}", tab.name())).role("img").child(board).child(media);
    let stage = Stage::new(zoom_of, natural, image)
        .grows(pic.svg)
        .icons(&ic::OUTLINE_MAGNIFIER_PLUS, &ic::OUTLINE_MAGNIFIER_MINUS, &ic::OUTLINE_EXPAND)
        .labels("Zoom in", "Zoom out", "Fit", "Zoom controls")
        .build(&tab.zoom, k, size);
    let sizer = pane.stage.clone();
    stage.on_layout_tx(move |_s: &mut Rundr, [_, _, w, h], tx| {
        let prev = sizer.get();
        if (prev[0] - w).abs() > 0.5 || (prev[1] - h).abs() > 0.5 {
            sizer.set([w, h]);
            tx.instant();
        } else {
            tx.live_only();
        }
    })
}

// ---- a table -----------------------------------------------------------------------------------------------------------------------------------

const ROW_H: f32 = 28.0;

fn column_width(chars: u8) -> f32 {
    48.0 + 7.5 * f32::from(chars)
}

/// One row of a table: header (row 0) or data, a cell each with its copy button under the pointer.
fn table_row(p: &Pal, doc: &Arc<Table>, n: usize) -> El {
    let pal = *p;
    doc.widths().iter().enumerate().fold(row().role("row").h(ROW_H).w_full(), |line, (i, chars)| {
        let value = doc.cell(n, i).unwrap_or("");
        let src = Arc::clone(doc);
        // The copy button is over the cell's right end, out of the flow: the text has the whole cell until the pointer is there.
        let copy = el()
            .key("copy")
            .role("button")
            .label("Copy cell")
            .help("Copy cell")
            .size(24.0, 24.0)
            .radius(4.0)
            .center()
            .fill(pal.layer1)
            .hover(pal.hover)
            .pin(None, Some(2.0), Some(4.0), None)
            .group_opacity(0.0, 1.0)
            .on_press_tx(move |_: &mut Rundr, tx: &mut Tx| tx.copy(src.cell(n, i).unwrap_or("").to_owned()))
            .child(icon(&ic::OUTLINE_COPY, 14.0).color(pal.icon_muted));
        let words = text(value.to_owned()).key("value").font(if n == 0 { UI_MED } else { UI }).color(pal.text).grow(1.0).min_w(0.0).shrink().selectable(true).truncate();
        let cell = row()
            .key(format!("tc-{n}-{i}"))
            .role(if n == 0 { "columnheader" } else { "cell" })
            .w(column_width(*chars))
            .min_w(column_width(*chars))
            .h(ROW_H)
            .pl(12.0)
            .pr(12.0)
            .center_y()
            .hover_group_focus()
            .child(words)
            .child(copy)
            .child(el().pin(None, None, Some(0.0), Some(0.0)).w(0.5).h_full().fill(pal.border_muted))
            .child(el().pin(Some(0.0), None, None, Some(0.0)).h(0.5).w_full().fill(pal.border_muted));
        line.child(cell)
    })
}

fn table(p: &'static Pal, tab: &Tab, doc: Arc<Table>) -> El {
    let width: f32 = doc.widths().iter().map(|c| column_width(*c)).sum();
    let truncated = doc.total_rows > doc.shown();
    let data = doc.shown().saturating_sub(1);
    let pal = *p;
    let rows_doc = doc.clone();
    let body = col()
        .key("rows")
        .role("table")
        .label(tab.path.clone())
        .w_full()
        .min_w(width)
        .growth(GrowthSpec::default())
        .virtual_rows(
            data + usize::from(truncated),
            ROW_H,
            |_: &Rundr, n| Cow::Owned(format!("tr-{n}")),
            move |_: &Rundr, n| {
                if n == data {
                    let note = format!("The first {} rows of {} are shown (the limit is {ROWS}).", rows_doc.shown().saturating_sub(1), rows_doc.total_rows.saturating_sub(1));
                    return row().role("note").h(ROW_H).px(16.0).center_y().child(text(note).font(UI_SMALL).color(pal.muted));
                }
                table_row(&pal, &rows_doc, n + 1)
            },
        )
        .virtual_rows_version(());
    // The header is the first row, kept at the top while the rows go under it.
    let header = table_row(p, &doc, 0).key("files-table-head").sticky_top(0.0).fill(p.layer1);
    let cell = tab.scroll.clone();
    col()
        .key(tab.scroll_key())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(p.bg_base)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_xy()
        .on_scroll_offset(move |pos| cell.set([pos.offset[1], pos.max[1]]))
        .child(col().key("files-table").w_full().min_w(width).child(header).child(body))
        .scroll_bar_styled(opencode_ui::scroller::native_bar(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_in_markdown_is_a_link_to_the_file_it_names_or_its_alt_text_and_nothing_is_fetched() {
        assert_eq!(safe("![logo](img/logo.png)"), "[logo](<img/logo.png>)");
        assert_eq!(safe("a ![](https://evil.example/x.png) b"), "a [Image](<https://evil.example/x.png>) b");
        assert_eq!(safe("![only alt]()"), "only alt");
        assert_eq!(safe("no images [link](a.md) here\n\n```\n![in code](x.png)\n```\n"), "no images [link](a.md) here\n\n```\n![in code](x.png)\n```\n", "a code block is not touched");
        assert_eq!(safe("![a [b]](c.png) and ![d](e.png)"), "[a b](<c.png>) and [d](<e.png>)");
    }

    #[test]
    fn a_checkerboard_is_a_ground_and_squares_on_every_other_cell_and_stays_small_for_a_big_area() {
        let a = rune::Color::WHITE;
        let b = rune::Color::BLACK;
        let small = checkerboard([32.0, 16.0], a, b);
        assert_eq!(small.ops.len(), 1 + 4, "the ground and two squares in each of the two rows");
        let huge = checkerboard([4000.0, 4000.0], a, b);
        assert!(huge.ops.len() < 6500, "{} squares", huge.ops.len());
        assert!(checkerboard([0.0, 10.0], a, b).ops.len() <= 1);
    }
}
