# lints

The repository's one dylint library. It holds only the lints a Tastemaker rule cannot
express because they need the compiler's resolved types; every other custom check is a
Tastemaker rule in `tastemaker/rules/`. Each product's `asymptote.toml` runs it
(`cargo dylint --path ../../tools/lints`), placed by the `asymptote-config` scaffold.

| lint | enforces |
|---|---|
| `nominal_boundary_type` | a `*Interface` trait in an `interface` module, and each implementation of it, never resolves to one of the representation types its own policy names (`src/boundary/types.rs`), however the type is written (aliases included); no configuration file changes the policy |
| `unproven_boundary_type` | an implementation's boundary type the compiler cannot prove nominal (a generic receiver whose bound admits a primitive) |
| `result_swallow` | Production calls to the inherent `Result::ok`, `unwrap_or`, `unwrap_or_else` and `unwrap_or_default` must propagate or explicitly handle the error. This includes defaulting a failed narrowing before or after constructing a semantic ID, position or count. The adjusted receiver must resolve to the standard `Result` ADT. Options, test-only items and explicit saturating arithmetic are unaffected. |

The `result_swallow` pass checks both method syntax and calls through resolved
function items. It checks the conversion itself, so moving a failed conversion
into a local before wrapping it still fails. Use `?` or match the error. For
telemetry, express saturation explicitly with operations such as `saturating_add`.

The pass checks packages selected by Cargo, including production bodies built
under `--test`. It skips integration test and benchmark targets, `#[test]` bodies
and items gated exclusively on tests or the workspace's `fixtures` feature.
Two cases carry through the original value without fabricating a replacement.

- `unwrap_or_else(PoisonError::into_inner)` recovers the guard from the error.
- For direct integer `TryFrom` calls between pointer-sized and fixed-width
  integers, `unwrap_or` is permitted when the target width proves the conversion
  cannot fail (`u32` or `u64` into a sufficiently wide `usize`, or `usize` into
  a sufficiently wide `u64`). The check still rejects `usize` to `u32` defaults.

```sh
cargo test
```
