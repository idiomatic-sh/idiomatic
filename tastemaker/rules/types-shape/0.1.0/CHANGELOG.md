# types-shape

## 0.1.0

New. Enforces that `**/types.rs` declares neither inherent `impl` blocks (`impl Type { ... }` without `for`) nor top-level free functions (`fn`), while allowing `struct`, `enum`, `type`, `const`, `use`, and trait implementations (`impl Trait for Type` such as `From`, `AsRef`, `Display`, and `Drop`).
