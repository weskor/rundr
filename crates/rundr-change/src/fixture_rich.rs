//! Generated `ui` blocks in prose, for the `*-rich-*` scenes and their tests: a walkthrough whose narrations end in blocks (a card of risks and a before and after;
//! facts, chips and a heading; blocks the checker refuses and one it takes; five blocks, the fifth over the count cap) and a request whose description holds one.
//! Fixed data. The blocks use the parts of `rune-parts`'s catalog; it has no table or stats part, so the facts are `kv` lines and the columns are a `row` of boxes.

use super::fixture::walkthrough_rich;
use rundr_explain::model::Walkthrough;

/// A risk list as a card, and a before and after as two columns.
pub const CARD: &str = "The cap is read once, in the retry loop, and a caller that used to wait forever now gets its error on the sixth failure. What to judge is below.

```ui
box Risks
  item {risk} Callers relied on endless retries · five may be too few
  item {proposal} The cap is not configurable · a constant for now
  item {done} The loop stops · covered by a test
```

And how the loop reads before and after the change:

```ui
row
  box Before
    text Retries until the call works.
    chips loop, unbounded
  arrow
  box After
    text Stops after five tries.
    chips loop, capped
```";

/// Facts as `kv` lines, chips, a heading, words and a rule.
pub const FACTS: &str = "The parser keeps the section git prints after the second at-sign pair, and the index hands it to every view. The facts of the change are below.

```ui
box What changed
  title The header reader
  kv Files: 3 · parse.rs, index.rs, rail.rs
  kv Lines: {done} +27 −3
  kv Tests: {done} 4 added · all pass
  kv Open question: {risk} Is an empty section a section?
  rule
  text Read parse.rs first; the other two follow it.
  chips parser, index, rail
```";

/// Two blocks the checker refuses (an unknown part with a did-you-mean, a bad indent) and one it takes.
pub const BAD: &str = "Two of the blocks below are not valid and stay code, each under one muted line; the third is drawn.

```ui
buton {primary} Ship
```

```ui
box Notes
 item {risk} one space of indent
```

```ui
box Fine
  item {done} This one passes the checker
```";

/// Five blocks: the first four are drawn, the fifth is over the count.
pub fn many() -> String {
    let block = |n: usize| format!("```ui\nbox Block {n}\n  item {{done}} Drawn · number {n}\n```\n");
    format!("Five small blocks in a row; only the first four are drawn.\n\n{}", (1..=5).map(block).collect::<Vec<_>>().join("\n"))
}

/// A request's description with a card in it.
pub const DESCRIPTION: &str = "## What this changes

The header reader keeps the section git prints after the second `@@`, so a hunk says **where** it is.

```ui
box Checklist
  item {done} Parser keeps the section · landed
  item {working} Rail shows it · on a branch
  item {risk} Empty sections · undecided
  kv Reviewers: two · one has answered
```

The tests cover the parser.";

/// [`walkthrough_rich`] with these narrations in its first four steps.
pub fn walkthrough() -> Walkthrough {
    let mut w = walkthrough_rich();
    w.steps[0].narration = CARD.to_owned();
    w.steps[1].narration = FACTS.to_owned();
    w.steps[2].narration = BAD.to_owned();
    w.steps[3].narration = many();
    w
}
