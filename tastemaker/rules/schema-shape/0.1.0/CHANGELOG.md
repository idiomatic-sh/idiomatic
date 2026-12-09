# schema-shape

## 0.1.0

New. Enforces that every `**/schema.rs` file declares at least one top-level type (`struct`, `enum`, `type` alias, or a `macro_rules!` generating a `struct`/`enum` with no `fn` tokens) and declares no functions outside standard value/conversion/formatting/lifecycle trait implementations (catching top-level `fn`, `mod hidden { fn ... }`, `const _: () = { fn ... }`), no inherent `impl` blocks, no non-standard business-logic trait `impl`s, and no `macro_rules!` containing `fn`.
