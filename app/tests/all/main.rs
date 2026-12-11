//! The one integration-test binary of `rundr` (one link, not one for each file of tests). Every test in `slow` starts the real binary headless (`--scene`, `--tree`, `--snap`) or a fake
//! `claude`, which costs a process each: `scripts/test.sh fast` skips them (`--skip slow::`), `full` and `gate` run them. How the window looks is checked by looking at it
//! (`scripts/look.sh`), not by a test: do not add a test of a position, a size, a colour or a string of the window here.

mod common;
mod scratch;
mod skill_catalog;
mod slow {
    mod change;
    mod film;
    mod hit;
    mod idle;
    mod keys;
    mod pane_menu;
    mod press_keeps_keys;
}
