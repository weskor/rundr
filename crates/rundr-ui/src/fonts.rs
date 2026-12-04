//! Which cut of a bundled font a weight asks for: OpenCode's declaration of its faces' weights (`apps/desktop/src/shell/appearance/mod.rs`, `FACE_WEIGHTS`; its Desktop's
//! `@font-face` rules, `opencode#64797`). OpenMono has two cuts, Regular and Bold. Without a declaration a face answers its own weight alone, and CSS's matching sends every weight
//! above 500 to the next heavier cut: inline code at 530 drew in Bold. Declared, **Regular answers every weight below 600 and Bold 600 and up**, so 400, 440, 450 and 530 are
//! Regular and 600 and 700 are Bold. IBM Plex Mono has Regular (400) and Medium (500) and needs none.
//!
//! Faces are registered when a text system is made, so this is installed before the first window (`install`), and the faces it governs are handed to the app spec, not added
//! afterwards (`Tx::add_font` takes no declaration).

use rune::text::FaceWeights;
use rune::{El, Family, TextStyle, col, row, text};

/// The weights the bundled mono faces answer.
pub const FACE_WEIGHTS: &[FaceWeights] = &[
    FaceWeights { family: "OpenMono", weight: 400.0, range: (100.0, 599.0) },
    FaceWeights { family: "OpenMono", weight: 700.0, range: (600.0, 900.0) },
];

/// Declares the weights, once, before the first text system.
pub fn install() {
    rune::text::set_face_weights(FACE_WEIGHTS);
}

/// The weights the app sets mono text in (`TextStyle`s: 400 and 440 in the diff, 450 on a selection's label, 530 of inline code, 600 and 700 of a heading in code), set in each
/// bundled mono family: the story that shows which cut each lands on (Regular below 600, Bold from 600 in OpenMono; Regular and Medium in IBM Plex Mono).
pub fn weights<H>(ctx: &crate::story::Ctx<H>, _layer: &mut Vec<El>) -> El {
    let sample = "fn main() { let n = 10 - 1; } // Ol1 0O";
    let mut columns = row().key("story-weights").gap(32.0).items_start();
    for family in ["OpenMono", "IBM Plex Mono"] {
        let mut column = col().key(format!("story-weights-{family}")).gap(6.0).child(text(family.to_owned()).font(ctx.k.ty.ui_medium).color(ctx.k.c.text_base));
        for weight in [400.0, 440.0, 450.0, 530.0, 600.0, 700.0] {
            let style = TextStyle::new(13.0, weight).lh(20.0).family(Family::Named(family));
            column = column.child(
                row()
                    .key(format!("story-weights-{family}-{weight}"))
                    .gap(12.0)
                    .center_y()
                    .child(text(format!("{weight}")).font(ctx.k.ty.small).color(ctx.k.c.text_faint).w(28.0))
                    .child(text(sample).font(style).color(ctx.k.c.text_base).single_line()),
            );
        }
        columns = columns.child(column);
    }
    columns
}
