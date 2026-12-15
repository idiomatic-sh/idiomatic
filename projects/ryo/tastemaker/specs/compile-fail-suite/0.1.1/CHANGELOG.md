## 0.1.1

Keep generated bindings and contract checks aligned with the Rust module import rules.

# compile-fail-suite 0.1.0

- Place required `tests/compile_fail.rs` (`count = 1`) and `tests/ui/{fail_*.rs,fail_*.stderr,pass_*.rs}` templates with exact parameterized `min-fail` and `min-pass` minimum case counts plus 1-to-1 `.rs`/`.stderr` snapshot pairing.
