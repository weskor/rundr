# Review notes: rundr feature/hunk-signatures: Name each hunk by the signature above it

- Range: `1f0c2b7..9be4a07`
- Notes: 2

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
