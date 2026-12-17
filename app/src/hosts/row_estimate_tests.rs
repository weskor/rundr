//! The scroll margin counts rows that are not laid out yet from an estimate (`ModExt::row_height`); once they are laid out the code view's own height is the truth, and the estimate must be the same row.

use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Runtime};
use rundr_feature_review::prelude::*;

/// A line's row of either drawing of the diff: `df<file>.<c|o|n><number>`.
fn is_line_row(key: &str) -> bool {
    let Some((file, line)) = key.strip_prefix("df").and_then(|k| k.split_once('.')) else { return false };
    file.bytes().all(|b| b.is_ascii_digit()) && line.strip_prefix(['c', 'o', 'n']).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The 300-character line of the whitespace fixture wraps (the option is on): its row is as tall as the estimate says, at two widths.
#[test]
fn the_estimate_of_a_wrapped_line_is_the_row_the_code_view_lays_out() {
    let home = rundr_testkit::tmp::Tmp::new("row-estimate");
    rundr_settings::set_test_home(home.to_path_buf());
    for width in [930.0, 1170.0] {
        let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
        let mut s = Rundr::new(Host { handle: app.handle() });
        let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "change-spaces").expect("the scene");
        build(&mut s);
        let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
        let mut rt = Runtime::with_text(s, crate::views::view, (width, 2400.0), Env::new(true, 1.0), text);
        rt.poll = Some(|s: &mut Rundr, _t: f64, tx: &mut rune::Tx| {
            tx.animated();
            s.poll(tx)
        });
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        let drawn = rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(is_line_row)).map(|e| e.rect[3]).fold(0.0, f32::max);
        let v = rt.state.changes.get("sp1").expect("the view");
        let estimated = (0..v.body.rows.len()).map(|i| v.row_height(i)).fold(0.0, f32::max);
        assert!(drawn > 2.0 * opencode_code_view::LINE_H, "the line wraps at {width}: {drawn}");
        assert_eq!(estimated, drawn, "the estimate is the drawn row at {width}");
    }
}
