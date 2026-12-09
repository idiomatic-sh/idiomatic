# schema-shape

## 0.1.0

New. Enforces that every `**/schema.rs` file declares at least one top-level type (`struct`, `enum`, or `type` alias) and declares no free functions or inherent `impl` blocks. Trait implementations (`impl Trait for Type`) and `const` items remain allowed.
