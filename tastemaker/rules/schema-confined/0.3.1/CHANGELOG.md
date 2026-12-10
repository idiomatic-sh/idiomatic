## 0.3.1

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

# schema-confined 0.3.0

Remove the manual `domain-shapes` allowlist parameter. Structurally recognize domain vocabulary types, error enums, and enum variants genuinely defined in non-adapter `types.rs`/`errors.rs` files while continuing to refuse wire schemas defined in `schemas.rs`, `adapters/*/types.rs`, or imported via `schemas::*`.

# schema-confined 0.2.0

Products can identify core relation descriptors whose Rust names end in Schema. The check continues to reject wire-schema uses with the same spelling.
