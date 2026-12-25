//! Automations, Settings and Add machine under a rule: the same 28 pt row as the lists above, the open page's row selected; on the rail, as icons.

use super::Ctx;
use crate::state::Rundr;
use rune::{El, Tx, col, icon};
use rune_kit::{ControlSize, IconButton, IconButtonVariant};
use rune_theme_opencode::icons as ic;
use rundr_ui::rows::{Mark, Row};
use rundr_ui::tokens::{self, space};
use serde_json::Value;

pub(super) fn footer(cx: &Ctx, rail: bool) -> El {
    let (s, k) = (cx.s, cx.k);
    let c = tokens::colors(k.dark);
    let rule = col().key("footer-rule").w_full().px(space::INSET).pt(space::S3).child(tokens::border::rule_h(c.border_muted).key("footer-divider"));
    let open = [s.toolbox.repositories.is_open(), s.autos.is_open(), s.page.open, false];
    let entry = |n: usize, glyph: &'static rune::Icon, label: &'static str, key: &'static str, command: &'static str| -> El {
        if rail {
            let b = IconButton::new(glyph).control_size(ControlSize::Large).variant(IconButtonVariant::GhostMuted).label(label).on_press(move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx)).build(k).key(key).preserve_focus_on_press(true);
            return rundr_settings::keys::tip_keys(&s.keys.map, b, label, Some(command));
        }
        let lead = icon(glyph, space::ICON).color(if open[n] { c.icon } else { c.icon_muted });
        // Automations that are on but cannot run: the row carries a warning dot, and says why.
        let off = if command == "automations.open" { rundr_feature_automations_ui::autos_engine_mark(s) } else { None };
        let mut row = Row::new(key, label).lead(lead).selected(open[n]).quiet(true);
        if off.is_some() {
            row = row.mark(Mark::State(rundr_ui::agent_mark::AgentState::NeedsYou)).mark_key("footer-automations-mark");
        }
        let needs = if n == 0 { s.toolbox.repositories.needs() } else { 0 };
        if needs > 0 {
            row = row.mark(Mark::Count(needs.to_string())).mark_key("footer-repositories-count");
        }
        let label = if needs > 0 { format!("{label}, {needs} waiting for you") } else { label.to_owned() };
        let row = row.build(k).label(label).preserve_focus_on_press(true).on_press(move |s: &mut Rundr, tx: &mut Tx| s.run(command, Value::Null, tx));
        // The row says its name: its tooltip is the reason it carries a dot, else its keys alone, on the row's trailing side.
        match off {
            Some(words) => rundr_ui::widgets::tip_row(row, words),
            None => rundr_settings::keys::tip_keys_only(&s.keys.map, row, Some(command), true),
        }
    };
    let update = rundr_feature_updates::view::footer_row(s, k, rail);
    let items = update.into_iter().chain([
        entry(0, &ic::BRANCH, "Repositories", "footer-repositories", "repositories.open"),
        entry(1, &rundr_ui::icons::CLOCK, "Automations", "footer-automations", "automations.open"),
        entry(2, &ic::SETTINGS_GEAR, "Settings", "footer-settings", "app.settings"),
        entry(3, &ic::PLUS, "Add machine", "footer-add-machine", "machine.add"),
    ]);
    let list = col().key("footer-list").w_full().px(if rail { 0.0 } else { space::INSET }).py(space::S3);
    let list = rundr_ui::roving::list(if rail { list.items_center() } else { list }.children(items), "Repositories, Automations, Settings and more");
    col().key("footer").w_full().child(rule).child(list)
}
