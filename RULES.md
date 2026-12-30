# RULES — Bulk-Crap-Uninstaller Rust port

Rules that every unit follows. Add with `rust-anything rules <repo> --add "<rule>"` when the user
corrects behavior.

1. Original source is the reference. Port faithfully first — same structure, types, names and error
   paths — then make it idiomatic. Do not fix bugs in the original; port them as they are.
2. Byte-exact equivalence is the bar for console output (`stdout`/`stderr`/exit codes) and exported
   data (`.json`/`.xml`/`.bcul`). Exact text, spacing, line endings and formatting.
3. Win32 access goes through the `windows` crate and the registry through `winreg`. No hand-written
   `extern "system"` bindings unless the `windows` crate is missing the API. Every `unsafe` block
   carries a `// SAFETY:` comment.
4. Errors are values. Return `Result` where the original throws or returns an error; never `unwrap`,
   `expect` or `panic!` on an input path. `// INFALLIBLE: <why>` only where the original also treats
   the state as impossible.
5. No stubs, `todo!`, `unimplemented!` or placeholders. Every condition in the source has its
   corresponding branch in Rust.
6. Comments say why, not what — the constraint, the failure a guard catches, the constant origin.
7. Unit tests cover the ported behavior (especially string/date/size formatting, registry path
   normalization, Sift4 distances, serializer output). `cargo test -p <crate>` must pass.
8. C# constructs: `int` wraps at 32 bits (`wrapping_*`), `float` computes in `f32`, strings are
   UTF-16 code units where indexing matters, `Dictionary`/`HashSet` order is never trusted in
   output, `Math.Round` is banker's rounding (halves to even), `(int)` truncates like `as i32`.
9. Culture: formatting follows the original's `CultureInfo` use. `InvariantCulture` matches Rust's
   plain `to_string` for integers; decimal/double point is `.` under invariant. `ToLowerInvariant`
   is per-character simple case folding, not Rust's `to_lowercase()`.
10. Existing repo structure stays; each unit crate lives in `rust/<crate>/` and is listed in
    `rust/Cargo.toml` `members` (already done for wave 0).
