//! Diagrams in prose, for the `change-read-diagram*` and `change-overview-diagram*` scenes and their tests: a walkthrough whose narrations hold fenced
//! ```` ```mermaid ```` blocks (a flowchart and a sequence diagram; a flowchart too wide for the column; two that cannot be drawn; one over the size
//! cap; seven in a row, one over the count cap) and a request whose description does. Fixed data.

use crate::fixture::walkthrough_rich;
use rundr_explain::model::Walkthrough;

/// A flowchart and a sequence diagram with prose around them.
pub const BASIC: &str = "The parser now keeps the section git prints after the second @@, and the index carries it on to the rail. This is the path a hunk's header takes:

```mermaid
flowchart LR
  P[Parse the header] --> S{Has a section?}
  S -->|yes| K[Keep it]
  S -->|no| N[Leave it empty]
  K --> I[Index]
  N --> I
  I --> R[Rail]
```

And this is what happens when the reader opens a step:

```mermaid
sequenceDiagram
  participant U as Reader
  participant V as Read page
  participant I as Index
  U->>V: open step 2
  V->>I: ask for the hunk header
  Note over V,I: one lookup per step
  I-->>V: signature
  V-->>U: title and lines
```

Nothing else about the page changes.";

/// A sequence diagram of eight participants, wider than any column it is drawn in, and a left-to-right chain, which the drawing turns top-down and which is
/// taller than the viewport lets show.
pub const WIDE: &str = "Eight parts take part in opening a page, so the exchange below is wider than the column: drag it, scroll it, or zoom.

```mermaid
sequenceDiagram
  participant B as Browser on a laptop
  participant E as Edge cache in front
  participant A as Auth service cluster
  participant P as Payments API server
  participant Q as Billing queue workers
  participant L as Audit log writer
  participant S as Search indexer
  participant N as Notification relay
  B->>E: a request arrives at the edge
  E->>A: is this session token still valid?
  A-->>E: yes, here is the account scope
  E->>P: forward the call with its scope
  P->>Q: enqueue the invoice with the scope
  Q->>L: record the invoice
  Q->>S: index the invoice
  S-->>N: tell the reader
  N-->>B: the page is ready
```

Every line then goes through the same nine stages, one after the other:

```mermaid
flowchart LR
  A1[Read the patch] --> A2[Parse the header] --> A3[Find the section] --> A4[Split the hunks] --> A5[Index every line] --> A6[Match the notes] --> A7[Lay out the rows] --> A8[Draw the page] --> A9[Mark what is seen]
```

The first four stages are the ones this change touches.";

/// One that no diagram type reads and one that names a type with nothing under it, and one that draws, between prose.
pub const BAD: &str = "The first block below is not a kind of diagram, the second names one and says nothing, and the third is fine.

```mermaid
notADiagram
  A --> B
```

```mermaid
flowchart TD
```

```mermaid
graph LR
  Ok[Still drawn] --> Next[After the ones that are not]
```";

/// The caps of the window's diagram blocks (`rundr_ui::mermaid::{MAX_SOURCE, MAX_DIAGRAMS}`: what is drawn of a text), which the fixture steps over; the window says them.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    pub source: usize,
    pub diagrams: usize,
}

/// More source than the cap allows, from a chain of steps that would otherwise draw.
pub fn over_the_size_cap(caps: Caps) -> String {
    let mut source = String::from("flowchart TD\n");
    let mut i = 0;
    while source.len() <= caps.source {
        source.push_str(&format!("  n{i}[Stage {i}] --> n{}\n", i + 1));
        i += 1;
    }
    format!("The diagram below has more than {} KB of source, which is more than is drawn.\n\n```mermaid\n{source}```\n\nThe words after it are as they were.", caps.source / 1024)
}

/// One more diagram than a text may have drawn.
pub fn over_the_count_cap(caps: Caps) -> String {
    let mut text = String::from("Several small diagrams in a row; only the first few are drawn.\n");
    for i in 0..=caps.diagrams {
        text.push_str(&format!("\n```mermaid\ngraph LR\n  A{i}[First] --> B{i}[Second]\n```\n"));
    }
    text
}

/// `fixture::walkthrough_rich` with a diagram or two in the narrations of its steps: [`BASIC`] on the first, [`WIDE`] on the second, [`BAD`] on the third,
/// [`over_the_size_cap`] on the fourth and [`over_the_count_cap`] on a fifth step that is the fourth's copy.
pub fn walkthrough(caps: Caps) -> Walkthrough {
    let mut w = walkthrough_rich();
    let mut fifth = w.steps[3].clone();
    fifth.id = "s5".to_owned();
    fifth.title = "Seven small diagrams".to_owned();
    fifth.narration = over_the_count_cap(caps);
    w.steps[0].narration = BASIC.to_owned();
    w.steps[1].narration = WIDE.to_owned();
    w.steps[2].narration = BAD.to_owned();
    w.steps[3].narration = over_the_size_cap(caps);
    w.steps.push(fifth);
    w
}

/// A request's description with a diagram in it: a heading, prose, a flowchart, a list, a sequence diagram and a block that is not a diagram.
pub const DESCRIPTION: &str = "## How a hunk gets its section

The header reader keeps the section git prints after the second `@@`, so a hunk says **where** it is.

```mermaid
flowchart LR
  P[Parse the header] --> S{Has a section?}
  S -->|yes| K[Keep it]
  S -->|no| N[Leave it empty]
  K --> I[Index]
  N --> I
```

- The parser reads it once
- The index keeps it for every view

### The exchange

```mermaid
sequenceDiagram
  participant R as Reader
  participant I as Index
  R->>I: hunk header
  I-->>R: signature
```

```mermaid
notADiagram
  A --> B
```

That is all there is to it.";
