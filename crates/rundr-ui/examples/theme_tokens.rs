//! Prints the colours of every theme in both appearances as JSON, for `scripts/guardrails/contrast.mjs`: the real `theme::pal` and `theme::kit`, so the contrast check
//! reads what the window is drawn with. `cargo run -q -p rundr-ui --example theme_tokens`.

use rune::Color;
use opencode_code_view::CodeLook;
use rundr_ui::{theme, tokens};

/// `#rrggbbaa` (rune's own conversion: its colours are not stored as sRGB bytes).
fn hex(c: Color) -> String {
    let h = c.hex();
    if h.len() == 7 { format!("{h}ff") } else { h }
}

fn main() {
    let mut themes = Vec::new();
    // The 47 themes with their own code colours (Code colours "From the theme"), then Pierre's, which every theme shares, as one more theme: `pierre`, in the default
    // theme's window. The diff checks draw code in the code's own ink (`code_text`: Pierre's, the theme's text for the rest, as the checks always read it).
    let pierre = |on: bool| theme::set_code_colors(on);
    let ids: Vec<(String, bool)> = opencode_ui::themes::all().iter().map(|t| (t.id.to_string(), false)).chain(std::iter::once(("pierre".to_owned(), true))).collect();
    for (id, is_pierre) in &ids {
        theme::set_color_theme(if *is_pierre { opencode_ui::themes::DEFAULT } else { id });
        pierre(*is_pierre);
        for dark in [true, false] {
            let p = theme::pal(dark);
            let look = CodeLook::new(p);
            let c = tokens::colors(dark);
            let mut colours = vec![
                ("deep", c.deep),
                ("base", c.base),
                ("layer1", c.layer1),
                ("layer2", c.layer2),
                ("text", c.text),
                ("code_text", if *is_pierre { look.plain } else { c.text }),
                ("code_number", look.faint),
                ("muted", c.muted),
                ("faint", c.faint),
                ("accent", c.accent),
                ("success", c.success),
                ("warning", c.warning),
                ("danger", c.danger),
                ("info", c.info),
                ("selection", c.selection),
                ("border_muted", c.border_muted),
                ("border", c.border),
                ("on_fill", p.on_fill),
                ("interactive", c.interactive),
                ("row_active", c.row_active),
                ("code_bg", look.bg),
                ("add_line", look.add.line),
                ("add_word", look.add.word),
                ("add_word_text", look.add.word_text),
                ("add_number", look.add.number),
                ("del_line", look.del.line),
                ("del_word", look.del.word),
                ("del_word_text", look.del.word_text),
                ("del_number", look.del.number),
                ("selected_row", look.selected),
                ("match_bg", look.match_bg),
                ("active_match_bg", look.active_match_bg),
                ("hit_wash", theme::hit_wash(p)),
            ];
            if *is_pierre {
                // What only Pierre's colours need: the syntax inks on a changed word's ground (a word keeps its colour) and the status inks of a file's name in the Review tree, on a
                // row and on the selected row (the kit's pressed wash).
                let s = p.syntax;
                colours.extend([
                    ("syn_comment", s.comment),
                    ("syn_string", s.string),
                    ("syn_keyword", s.keyword),
                    ("syn_primitive", s.primitive),
                    ("syn_property", s.property),
                    ("syn_ty", s.ty),
                    ("syn_constant", s.constant),
                    ("syn_punctuation", s.punctuation),
                    ("syn_variable", s.variable),
                    ("syn_parameter", s.parameter),
                    ("syn_operator", s.operator),
                    ("syn_regexp", s.regexp),
                ]);
                let marks = theme::name_marks(dark).expect("Pierre tints the name");
                colours.extend([("mark_added", marks.added), ("mark_modified", marks.modified), ("mark_deleted", marks.deleted), ("tree_pressed", c.pressed)]);
            }
            let body: Vec<String> = colours.iter().map(|(name, c)| format!("\"{name}\":\"{}\"", hex(*c))).collect();
            themes.push(format!("{{\"id\":\"{}\",\"appearance\":\"{}\",\"c\":{{{}}}}}", id, if dark { "dark" } else { "light" }, body.join(",")));
        }
    }
    println!("{{\"themes\":[{}]}}", themes.join(",\n"));
}
