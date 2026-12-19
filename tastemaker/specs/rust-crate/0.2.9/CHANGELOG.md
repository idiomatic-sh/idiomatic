## 0.2.9

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.2.8

Keep generated bindings and contract checks aligned with the Rust module import rules.

## 0.2.7

Place the BDD runner imports in the file header and keep feature and background counts distinct.

## 0.2.6

Prove flat domain helpers through direct assertions on their returned values. Layered runners keep the case table contract.

## 0.2.5

Keep the test runner and its rows crate-visible under the private test module. Classify error expectations using all three supported failure words.

## 0.2.4

Require a package heading, a short purpose paragraph and one visible Rust example under Usage example in each crate README.

Declare the registry and its tests when the product owns linked providers. Require an explicit benchmark dispatch implementation before the target can pass.

## 0.2.3

Carry each selected workflow through startup and publish only the command or resource boundary.

## 0.2.2

Gate the generated cases module on test builds.

## 0.2.1

Expose construction through src/factory.rs and keep implementation choices at the edge.

## 0.2.0

Expose inbound contracts and explicit construction. Keep internal timing support private.

## 0.1.2

Declare a flat concept on first writing when a direct source directory and its matching module file are both placed. Leave the crate root and test support to their own declarations.

## 0.1.1

- Replace RyoQL `in [...]` with `glob_any` for published tm 0.1.4 compatibility.

# rust-crate 0.1.0

Initial release of the zero-mirror Rust crate spec: validates `Cargo.toml` workspace inheritance, bench/bdd registration, and `README.md` top-heading consistency structurally via `cargo-manifest-shape` without repeating `package`, `library`, `binary`, or `distribution` parameters, and folds optional `build.rs`, `tests/compile_fail.rs`, and `tests/ui/*` templates alongside `compiler-ui`.
