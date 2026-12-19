## 0.2.2

Resolve package identities from manifests and preserve dependency checks across aliases.

## 0.2.1

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

# test-imports

## 0.2.0

Replace the manual `test-contracts` allowlist with structural crate-root public API verification: integration tests may reference items explicitly exported at another workspace crate's root (`src/lib.rs` plain `pub use`, `pub` item, `#[macro_export]`, or `pub use *::{types,errors,interface}::*` PascalCase types) and permitted public contract modules (`allowed` / `fixtures`), while strictly forbidding deep internal module paths (`*::service::*`, `*::adapters::*`, `*::use_case::*`, `*::concepts::*`), non-exported submodules, `pub(crate)` re-exports, and whole-crate aliases.

## 0.1.0

A crate's integration tests name no other crate of the repository outside what `allowed` lists and its `fixtures`; a crate of the repository is one whose manifest declares a `[lib]` name.

Edited in place: a use case's `use_case.rs` constructor is named as a contract path beside its `interface.rs` and `types.rs`.
