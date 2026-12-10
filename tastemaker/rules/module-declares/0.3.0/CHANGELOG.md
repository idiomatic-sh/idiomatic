# module-declares 0.3.0

Replace the manual `native-suite-modules` allowlist parameter with structural depth-matched same-crate `tests/support/` recognition on `*_test.rs` files. Production files, wrong-depth crate-escaping `#[path]` attributes, and `..` traversal smuggling remain strictly refused.

# module-declares 0.2.1

A source-local test may load the exact test-support file in the work order. The same path on a production file remains a violation.
