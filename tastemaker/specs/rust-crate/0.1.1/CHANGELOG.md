## 0.1.1

- Declare flat domain concepts on first writing when both the concept directory and its sibling module are placed. Keep the crate root and test support under their own declarations.

- Replace RyoQL `in [...]` with `glob_any` for published tm 0.1.4 compatibility.

# rust-crate 0.1.0

Initial release of the zero-mirror Rust crate spec: validates `Cargo.toml` workspace inheritance, bench/bdd registration, and `README.md` top-heading consistency structurally via `cargo-manifest-shape` without repeating `package`, `library`, `binary`, or `distribution` parameters, and folds optional `build.rs`, `tests/compile_fail.rs`, and `tests/ui/*` templates alongside `compiler-ui`.
