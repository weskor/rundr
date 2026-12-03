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
    for t in opencode_ui::themes::all().iter() {
        theme::set_color_theme(&t.id);
        for dark in [true, false] {
            let p = theme::pal(dark);
            let look = CodeLook::new(p);
            let c = tokens::colors(dark);
            let colours = [
                ("deep", c.deep),
                ("base", c.base),
                ("layer1", c.layer1),
                ("layer2", c.layer2),
                ("text", c.text),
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
            let body: Vec<String> = colours.iter().map(|(name, c)| format!("\"{name}\":\"{}\"", hex(*c))).collect();
            themes.push(format!("{{\"id\":\"{}\",\"appearance\":\"{}\",\"c\":{{{}}}}}", t.id, if dark { "dark" } else { "light" }, body.join(",")));
        }
    }
    println!("{{\"themes\":[{}]}}", themes.join(",\n"));
}
