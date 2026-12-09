# types-shape

## 0.1.0

New. Enforces that `**/types.rs` declares neither inherent `impl` blocks (`impl Type { ... }` without `for`), nor non-standard business-logic trait `impl` blocks, nor functions outside standard value/conversion/formatting/lifecycle trait implementations (catching top-level `fn`, `mod hidden { fn ... }`, and `const _: () = { fn ... }`), while allowing `struct`, `enum`, `type`, `const`, `use`, and standard trait `impl`s (`From`, `TryFrom`, `AsRef`, `Display`, `Drop`, etc.).
