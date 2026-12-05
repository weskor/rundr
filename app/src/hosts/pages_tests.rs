//! One page at a time: whichever of Settings, Automations and the Board opens last is the only one open, and the keys go to it, not to a page left open underneath.

use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

fn open(s: &Rundr) -> [bool; 3] {
    [s.page.open, s.autos.is_open(), rundr_feature_board::BoardHost::board(s).is_open()]
}

#[test]
fn opening_a_page_closes_the_other_two_and_the_keys_go_to_it() {
    let home = rundr_testkit::tmp::Tmp::new("pages");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    (crate::scenes::table().iter().find(|(n, _)| *n == "board").expect("the board scene").1)(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    let pages = [("app.settings", 0), ("automations.open", 1), ("board.open", 2)];
    for (first, a) in pages {
        for (second, b) in pages.into_iter().filter(|(_, b)| *b != a) {
            rt.update(|s, tx| {
                s.show_page(super::Front::Panes);
                s.run(first, Value::Null, tx);
                s.run(second, Value::Null, tx);
            });
            assert_eq!(open(&rt.state), std::array::from_fn(|i| i == b), "{first}, then {second}: only the second is open");
            for _ in 0..3 {
                rt.update_if(|s, tx| s.handle_key(&KeyEvent { key: Key::Escape, mods: Mods::default() }, tx, false));
            }
            assert_eq!(open(&rt.state), [false; 3], "{first}, then {second}: Escape reaches {second} and nothing is left under it");
        }
    }
}
