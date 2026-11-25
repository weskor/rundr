//! The request's discussion for the `change-discussion` scenes and the tests: seven threads of a GitLab merge request on the standard fixture change
//! (`fixture`): four on lines of it (two that wait for an answer on `parse.rs`, one of them on a removed line, one that waits on `fold.rs`, one resolved
//! and folded), one written against a commit that has since changed that line (outdated), one on the request as a whole and one resolved on a file the
//! change does not touch. Fixed data: no forge is asked. Times are counted back from the clock at the start of the run, so a picture reads the same on
//! any day. Where each thread sits is given by hand, as `rundr_explain::discussion::place` would say it for these positions.

use super::fixture;
use rundr_explain::discussion::{Placed, Placement, Why};
use rundr_explain::forge::{Discussions, Note, Position, Resolution, Side, Thread};
use rundr_explain::model::{DiffIndex, Forge};

/// The commit the outdated thread was written against.
const OLD_HEAD: &str = "3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b";

fn note(id: &str, author: &str, ago: u64, now_secs: i64, body: &str) -> Note {
    Note { id: id.to_owned(), author: author.to_owned(), created_at: Some(now_secs - ago as i64), body: body.to_owned(), body_cut: false }
}

fn position(path: &str, side: Side, line: Option<u32>, head: &str) -> Position {
    Position { path: path.to_owned(), old_path: None, side, line, start: None, base_sha: Some(fixture::BASE.to_owned()), start_sha: Some(fixture::BASE.to_owned()), head_sha: Some(head.to_owned()) }
}

const HOUR: u64 = 3_600;
const DAY: u64 = 86_400;

/// The seven threads, in the forge's order.
pub fn discussions(now_ms: u64) -> Discussions {
    let now = (now_ms / 1000) as i64;
    let thread = |id: &str, resolution: Resolution, notes: Vec<Note>, position: Option<Position>| Thread { id: id.to_owned(), resolution, notes, position };
    let threads = vec![
        thread(
            "t1",
            Resolution::Unresolved,
            vec![
                note("n1", "bo", 2 * DAY, now, "Naming this `section` shadows the `Header.section` field a few lines below.\n\nMaybe `tail_section`, or keep `tail` and trim where it is used?"),
                note("n2", "ana", DAY, now, "It is the same value, so the shadowing is on purpose. I will say so in a comment."),
                note("n3", "weskor", 5 * HOUR, now, "A comment is fine. See [what git prints after the second `@@`](https://git-scm.com/docs/git-diff)."),
            ],
            Some(position(fixture::PARSE, Side::New, Some(10), fixture::HEAD)),
        ),
        thread(
            "t2",
            Resolution::Unresolved,
            vec![note("n4", "di", 3 * HOUR, now, "Do we still need `old_len` in `Header`? It was only used for the counts:\n\n```rust\nSome(Header { old_start, new_start })\n```")],
            Some(position(fixture::PARSE, Side::Old, Some(13), fixture::HEAD)),
        ),
        thread(
            "t3",
            Resolution::Resolved,
            vec![note("n5", "bo", 6 * DAY, now, "Is `~` a marker git prints?"), note("n6", "ana", 5 * DAY, now, "No, it is what `--word-diff` prints. Kept so the export reads it.")],
            Some(position(fixture::PARSE, Side::New, Some(41), fixture::HEAD)),
        ),
        thread(
            "t4",
            Resolution::Unresolved,
            vec![note("n7", "ana", 20 * HOUR, now, "Two pushes where one `format!` did it: on purpose?\n\n![the output](https://example.com/out.png)")],
            Some(position(fixture::FOLD, Side::New, Some(31), fixture::HEAD)),
        ),
        thread(
            "t5",
            Resolution::Unresolved,
            vec![note("n8", "cy", 8 * DAY, now, "This arm is unreachable now that the backslash is matched above it.")],
            Some(position(fixture::PARSE, Side::New, Some(44), OLD_HEAD)),
        ),
        thread("t6", Resolution::Unresolved, vec![note("n9", "di", DAY + 2 * HOUR, now, "Please squash the fixups before this merges.")], None),
        thread(
            "t7",
            Resolution::Resolved,
            vec![note("n10", "bo", 9 * DAY, now, "Re-export `parse` here too."), note("n11", "weskor", 8 * DAY, now, "Done in the next commit.")],
            Some(position("src/review/mod.rs", Side::New, Some(12), OLD_HEAD)),
        ),
    ];
    Discussions { number: 565, forge: Forge::Gitlab, threads, truncated: false }
}

/// Where each of the seven sits in `index`'s diff, by hand.
pub fn placements(index: &DiffIndex) -> Vec<Placement> {
    let file = |path: &str| index.files.iter().position(|f| f.path == path).unwrap_or_else(|| unreachable!("the fixture change has {path}"));
    let inline = |path: &str, side: Side, line: u32| Placement::Inline(Placed { file: file(path), side, line, start: None });
    vec![
        inline(fixture::PARSE, Side::New, 10),
        inline(fixture::PARSE, Side::Old, 13),
        inline(fixture::PARSE, Side::New, 41),
        inline(fixture::FOLD, Side::New, 31),
        Placement::Outdated(Why::Changed),
        Placement::General,
        Placement::Outdated(Why::FileNotInDiff),
    ]
}
