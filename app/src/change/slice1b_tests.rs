//! The second round of the Changes view: the separators' one button, hiding whitespace changes and test files, expand all and collapse all, the signature
//! of a hunk with no separator above it, the Changes view's setting, files that have no lines, and a narrow window. What is drawn in pixels (the tint of a
//! line a note is on, the grey badge of a file) is read back from a picture in `app/tests/next.rs`.

use rundr_feature_review::traits::*;
use rundr_settings::seq::Act;
use rundr_change::rows::Row;
use super::tests::runtime;
use super::view_tests::{act, window, view};
use crate::state::Rundr;
use rune::{Runtime, Tx};

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

// ---- the separator's one button ---------------------------------------------------------------------------------------------------------------

// ---- hide whitespace changes -------------------------------------------------------------------------------------------------------------------

// ---- hide test files ---------------------------------------------------------------------------------------------------------------------------

// ---- expand all and collapse all -----------------------------------------------------------------------------------------------------------

// ---- a hunk with no separator above it ------------------------------------------------------------------------------------------------------

// ---- the setting ----------------------------------------------------------------------------------------------------------------------------

// ---- files that have no lines ------------------------------------------------------------------------------------------------------------------

#[test]
fn a_binary_file_a_file_that_was_moved_and_a_file_too_large_to_read_say_so_in_the_code_view_s_row() {
    let mut s = window("kinds-of-file", "change-files");
    let files: Vec<String> = view(&s).body.diff.files().iter().map(|f| f.path().to_owned()).collect();
    let (logo, moved, large) = (files.iter().position(|p| p == "assets/logo.png").unwrap(), files.iter().position(|p| p == "src/new_name.rs").unwrap(), files.iter().position(|p| p == "data/dump.json").unwrap());
    // The binary files start folded; the one that was moved has no lines and shows its row.
    let mut tx = Tx::default();
    for f in [logo, large] {
        let at = view(&s).body.rows.iter().position(|r| *r == Row::File(f as u32)).unwrap();
        s.changes.get_mut("sp1").unwrap().move_to(at, &mut tx);
        act(&mut s, Act::Activate);
        assert!(!view(&s).body.diff.collapsed(f), "{f} is open");
    }
    let mut rt = runtime(s, (1280.0, 800.0));
    frames(&mut rt, 6);
    let note = |rt: &Runtime<Rundr>, f: usize| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&format!("df{f}.note"))).map(|e| (e.rect, e.label.unwrap_or_default()));
    for (f, words) in [(logo, "Binary file"), (moved, "File moved without changes"), (large, "Too large to show (over 2 MB)")] {
        let (r, label) = note(&rt, f).unwrap_or_else(|| panic!("{f} has a row"));
        // The vendored viewer's note row is `NOTE_H`; the kit's is its own 40 (private upstream, as its gap row's 32).
        assert_eq!(r[3], if rundr_ui::kitdiff::on() { 40.0 } else { opencode_code_view::NOTE_H }, "{f}: a row of the code view's note height");
        assert!(label.contains(words), "{f}: {label:?}");
    }
    // Each is a row of the model too, so the cursor can stand on it.
    for f in [logo, moved, large] {
        assert!(rt.state.changes["sp1"].body.rows.contains(&Row::Note(f as u32)));
    }
}

// ---- a narrow window ---------------------------------------------------------------------------------------------------------------------------

