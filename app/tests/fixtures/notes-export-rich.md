# Review notes: rundr feature/hunk-signatures: Name each hunk by the signature above it

- Range: `1f0c2b7..9be4a07`
- Notes: 2

## Look closely

1 of 3 done.

- [x] **Carry it in the header** (`src/review/parse.rs:13`, done): Every caller that builds a Header by hand must now give a section.
- [ ] **Read the surroundings** (`src/review/fold.rs:27-29`, not done): The bar's words changed with no test over them: check the wording.
- [ ] **Two small follow-ups** (`src/review/parse.rs:41`, `src/review/fold.rs:30-31`, not done): The markers the reader accepts are a contract with whatever prints the patch.
  - **A** `src/review/parse.rs:41`: Why a tilde?: Only the minus and the plus were in the patch format.
  - **B** `src/review/fold.rs:30`: The count alone: The bar's number no longer shares a format string with the name.
  - **C** `src/review/fold.rs:31`: The name: It keeps its own push, so dropping it later is a one-line delete.

## `src/review/parse.rs`

### `src/review/parse.rs:10`

```diff
+    let (new, section) = rest.split_once(" @@")?;
```

Is `section` trimmed anywhere else? The header keeps whatever git prints.

### `src/review/parse.rs:41-42`

```diff
-        '-' => Some(Line::Removed(text)),
+        '-' | '~' => Some(Line::Removed(text)),
         ' ' => Some(Line::Context(text)),
```

Why a tilde? Only the minus and the plus were in the patch format.
