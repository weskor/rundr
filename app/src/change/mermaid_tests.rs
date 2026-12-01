//! The diagrams of a text: which fences are cut out, what the caps and the reader leave undrawn, and how long a source of the largest size takes.

use super::mermaid::{self, Fence, MAX_DIAGRAMS, MAX_SOURCE, Run, Why, cap, caption, fenced, guard, plan, split};
use super::mermaid_view::{STEP, ZOOM_MAX, ZOOM_MIN, Zoom, scroll_for, zoomed};
use crate::theme;
use rune_kit::MarkdownStyle;
use std::time::{Duration, Instant};

const FLOW: &str = "graph LR\n  A[Read] --> B{Valid?}\n  B -->|yes| C[Draw]\n  B -->|no| D[Code block]";
const SEQ: &str = "sequenceDiagram\n  participant U as You\n  participant A as App\n  U->>A: press\n  A-->>U: a drawing";

fn block(info: &str, source: &str) -> String {
    format!("```{info}\n{source}\n```")
}

fn fences(text: &str) -> Vec<Fence> {
    split(text).unwrap_or_default().into_iter().filter_map(|r| if let Run::Fence(f) = r { Some(f) } else { None }).collect()
}

fn prose<'a>(text: &'a str, runs: &[Run]) -> Vec<&'a str> {
    runs.iter().filter_map(|r| if let Run::Prose(range) = r { Some(&text[range.clone()]) } else { None }).collect()
}

/// A page as the Read layout would draw it: a plan of `source` at the column width, in `dark` or light.
fn planned(source: &str, index: usize, dark: bool) -> Result<std::rc::Rc<mermaid::Built>, Why> {
    let k = theme::kit(dark);
    plan(source, index, k, &MarkdownStyle::from_kit(k), 560.0)
}

#[test]
fn a_text_without_a_diagram_fence_is_not_cut() {
    assert!(split("Plain narration.\n\nA second paragraph that says mermaid in passing.").is_none());
    assert!(split(&format!("Code, not a diagram:\n\n{}", block("rust", "fn main() {}"))).is_none());
    assert!(split("").is_none());
}

#[test]
fn prose_and_fences_come_apart_in_order_with_the_blank_lines_dropped() {
    let text = format!("First, the idea.\n\n{}\n\nThen the exchange:\n\n{}\n\nLast words.\n", block("mermaid", FLOW), block("mermaid", SEQ));
    let runs = split(&text).unwrap();
    assert_eq!(prose(&text, &runs), ["First, the idea.", "Then the exchange:", "Last words."]);
    let found = fences(&text);
    assert_eq!(found.iter().map(|f| f.source.trim_end()).collect::<Vec<_>>(), [FLOW, SEQ]);
    assert_eq!(found.iter().map(|f| f.index).collect::<Vec<_>>(), [0, 1]);
    assert!(matches!(runs[0], Run::Prose(_)) && matches!(runs[1], Run::Fence(_)) && matches!(runs[3], Run::Fence(_)) && matches!(runs[4], Run::Prose(_)));
    // A fence at either end of the text leaves no empty prose around it.
    let bare = block("mermaid", FLOW);
    assert_eq!(split(&bare).unwrap().len(), 1);
}

#[test]
fn a_fence_is_a_diagram_by_its_first_word_whatever_follows_and_in_any_case() {
    for info in ["mermaid", "mermaid {theme=dark}", "Mermaid", "MERMAID title=\"x\"", "mermaid,ignore"] {
        assert_eq!(fences(&block(info, FLOW)).len(), 1, "```{info}");
    }
    for info in ["mermaids", "text mermaid", "mermaidjs", ""] {
        assert!(split(&block(info, FLOW)).is_none(), "```{info}");
    }
}

#[test]
fn a_fence_inside_a_longer_fence_or_a_list_or_a_quote_is_not_cut_out() {
    let inside = format!("````markdown\n{}\n````", block("mermaid", FLOW));
    assert!(split(&inside).is_none(), "a diagram in a code block that shows markdown is code");
    let listed = format!("- an item\n\n  {}\n", block("mermaid", FLOW).replace('\n', "\n  "));
    assert!(split(&listed).is_none(), "a diagram in a list item is the kit's");
    let quoted = format!("> {}\n", block("mermaid", FLOW).replace('\n', "\n> "));
    assert!(split(&quoted).is_none(), "a diagram in a quote is the kit's");
    // The top-level one next to a nested one is cut, and the count goes on through the nested one.
    let both = format!("{listed}\n{}\n", block("mermaid", SEQ));
    assert_eq!(fences(&both).iter().map(|f| f.index).collect::<Vec<_>>(), [1]);
}

#[test]
fn a_fence_that_is_not_closed_runs_to_the_end_of_the_text() {
    let text = format!("Before.\n\n```mermaid\n{FLOW}");
    let found = fences(&text);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source.trim_end(), FLOW);
    assert_eq!(found[0].range.end, text.len());
}

#[test]
fn nested_fences_over_the_caps_become_plain_code_and_the_rest_are_left() {
    let big = "x".repeat(MAX_SOURCE + 1);
    let listed = |source: &str| format!("- item\n\n  ```mermaid\n  {source}\n  ```\n");
    let guarded = guard(&listed(&big)).expect("a source over the cap is guarded");
    assert!(guarded.contains("```text\n") && !guarded.contains("mermaid"), "{guarded:?}");
    assert!(guard(&listed(FLOW)).is_none(), "a nested diagram within the caps is the kit's as it is");
    let many: String = (0..MAX_DIAGRAMS + 2).map(|_| listed("graph TD\n  A-->B")).collect::<Vec<_>>().join("\n");
    let guarded = guard(&many).unwrap();
    assert_eq!(guarded.matches("```mermaid").count(), MAX_DIAGRAMS, "the first {MAX_DIAGRAMS} stay diagrams");
    assert_eq!(guarded.matches("```text").count(), 2);
}

#[test]
fn a_thread_the_kit_draws_whole_is_capped_at_top_level_too() {
    let big = "x".repeat(MAX_SOURCE + 1);
    assert!(cap(&block("mermaid", FLOW)).is_none());
    let capped = cap(&block("mermaid", &big)).expect("a top-level source over the cap");
    assert!(capped.starts_with("```text\n"), "{:?}", &capped[..20]);
    assert!(guard(&block("mermaid", &big)).is_none(), "the description's top-level fences are the planner's, not the guard's");
    let many: String = (0..MAX_DIAGRAMS + 1).map(|_| block("Mermaid", FLOW)).collect::<Vec<_>>().join("\n\n");
    assert_eq!(cap(&many).unwrap().matches("```text").count(), 1);
}

#[test]
fn a_flowchart_and_a_sequence_diagram_are_drawn_in_both_themes() {
    for dark in [true, false] {
        for source in [FLOW, SEQ] {
            let built = planned(source, 0, dark).unwrap_or_else(|why| panic!("{source:?}: {why:?}"));
            assert!(built.size[0] > 40.0 && built.size[1] > 40.0, "{:?}", built.size);
        }
    }
}

#[test]
fn what_cannot_be_drawn_says_why() {
    assert_eq!(planned("this is not a diagram\nat all", 0, true).err(), Some(Why::Unsupported));
    assert_eq!(planned("notADiagramType\n  A --> B", 0, true).err(), Some(Why::Unsupported));
    assert_eq!(planned("graph TD", 0, true).err(), Some(Why::Unsupported), "a header with nothing under it");
    assert_eq!(planned("  \n\n", 0, true).err(), Some(Why::Empty));
    assert_eq!(planned(FLOW, MAX_DIAGRAMS, true).err(), Some(Why::TooMany));
    assert!(planned(FLOW, MAX_DIAGRAMS - 1, true).is_ok());
    let big = format!("graph TD\n{}", " ".repeat(MAX_SOURCE));
    assert_eq!(planned(&big, 0, true).err(), Some(Why::TooLarge(big.len())));
    for why in [Why::Empty, Why::TooLarge(30_000), Why::TooMany, Why::Unsupported, Why::Failed] {
        assert!(!why.words().is_empty());
    }
    assert!(Why::TooLarge(30_000).words().contains("20 KB"));
}

#[test]
fn a_source_that_is_not_html_is_drawn_as_text_and_nothing_else_reads_it() {
    // Markup in a label is a label: the drawing is made, with no script, no link, no fetch.
    let source = "graph TD\n  A[\"<script>alert(1)</script><img src=https://example.com/x.png>\"] --> B[\"<a href='https://example.com'>go</a>\"]";
    assert!(planned(source, 0, true).is_ok());
}

/// Sources that make a layout work hard, as large as the reader takes them (it leaves a drawing of more than 400 items as source): dense and long-labelled
/// flowcharts, nested subgraphs, a long sequence, and one more than it takes.
fn pathological() -> Vec<(&'static str, String)> {
    let graph = |nodes: usize, edges: usize, label: &str| {
        let mut s = String::from("graph LR\n");
        for i in 0..edges {
            s.push_str(&format!("n{}[{label}{i}] -->|e{i}| n{}\n", (i * 7) % nodes, (i * 13 + 5) % nodes));
        }
        s
    };
    let mut nested = String::from("graph TD\n");
    for d in 0..8 {
        nested.push_str(&format!("{}subgraph s{d}\n{}a{d}-->b{d}\n", " ".repeat(d), " ".repeat(d + 1)));
    }
    nested.push_str("  a-->b\n");
    nested.push_str(&"end\n".repeat(8));
    let sequence = format!("sequenceDiagram\n{}", (0..390).map(|i| format!("  p{}->>p{}: message number {i}\n", i % 12, (i * 7 + 1) % 12)).collect::<String>());
    vec![
        ("dense", graph(30, 369, "node ")),
        ("crossing", graph(60, 339, "a long label of several words ")),
        ("wide", graph(199, 200, "node ")),
        ("nested", nested),
        ("sequence", sequence),
        ("too many", graph(200, 401, "node ")),
        ("over the cap", format!("graph TD\n{}", "a-->b\n".repeat(MAX_SOURCE / 6))),
    ]
}

#[test]
fn a_source_at_the_caps_is_laid_out_in_a_blink_and_the_rest_is_left_as_code() {
    let mut drawn = 0;
    for (name, source) in pathological() {
        let started = Instant::now();
        let result = planned(&source, 0, true);
        let took = started.elapsed();
        assert!(took < Duration::from_secs(3), "{name}: {took:?} for {} bytes", source.len());
        drawn += usize::from(result.is_ok());
        if name == "over the cap" {
            assert_eq!(result.err(), Some(Why::TooLarge(source.len())));
        }
    }
    assert!(drawn >= 5, "the heavy sources are really drawn, not refused: {drawn}");
}

#[test]
fn a_laid_out_diagram_is_kept_for_the_next_frame() {
    let first = planned(FLOW, 0, true).unwrap();
    let again = planned(FLOW, 0, true).unwrap();
    assert!(std::rc::Rc::ptr_eq(&first, &again), "the same source in the same colours and width is laid out once");
    let light = planned(FLOW, 0, false).unwrap();
    assert!(!std::rc::Rc::ptr_eq(&first, &light), "another theme is another layout");
}

#[test]
fn the_caption_is_the_first_line_that_says_what_it_is() {
    assert_eq!(caption("graph LR\n A-->B"), "graph LR");
    assert_eq!(caption("%% a comment\n\nsequenceDiagram\n a->>b: hi"), "sequenceDiagram");
    assert_eq!(caption("---\ntitle: x\n---\nflowchart TD"), "title: x");
    assert_eq!(caption(""), "diagram");
    assert!(caption(&format!("graph {}", "x".repeat(80))).chars().count() == 41);
}

#[test]
fn a_source_that_is_not_drawn_is_fenced_longer_than_any_backticks_in_it() {
    assert_eq!(fenced("a --> b"), "```\na --> b\n```\n");
    let tricky = "a\n```\nb";
    let out = fenced(tricky);
    assert!(out.starts_with("````\n") && out.trim_end().ends_with("\n````"), "{out:?}");
    assert!(split(&out).is_none(), "and it is not a diagram fence");
}

#[test]
fn zoom_stays_within_its_limits_and_a_step_back_returns() {
    assert_eq!(zoomed(1.0, Zoom::By(STEP)), STEP);
    assert!((zoomed(zoomed(1.0, Zoom::By(STEP)), Zoom::By(1.0 / STEP)) - 1.0).abs() < 1e-6);
    assert_eq!(zoomed(ZOOM_MAX, Zoom::By(STEP)), ZOOM_MAX);
    assert_eq!(zoomed(ZOOM_MIN, Zoom::By(1.0 / STEP)), ZOOM_MIN);
    assert_eq!(zoomed(3.2, Zoom::Fit), 1.0);
}

#[test]
fn zooming_about_a_point_keeps_the_drawing_under_it() {
    // The padding is 12: a point of the drawing at (x - 12) / zoom stays at the pointer.
    let (offset, about) = ([100.0, 40.0], [200.0, 80.0]);
    let (from, to) = (1.0, 2.0);
    let go = scroll_for(offset, about, from, to);
    for a in 0..2 {
        let drawing = (offset[a] + about[a] - 12.0) / from;
        assert!(((go[a] + about[a] - 12.0) / to - drawing).abs() < 1e-3, "axis {a}");
    }
    // Zooming out from the start does not scroll to before it.
    assert_eq!(scroll_for([0.0, 0.0], [12.0, 12.0], 2.0, 1.0), [0.0, 0.0]);
}
