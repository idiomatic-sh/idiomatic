## 0.3.2

Allow a nested provider benchmark to share `tests/support/provider/factory.rs` with its unit tests.

## 0.3.1

Allow a nested provider benchmark to share the same test builder as its unit tests.

# no-path-attribute 0.3.0

Replace the manual `native-suite-modules` allowlist parameter with structural same-crate test/bench `#[path]` conventions: depth-matched crate-local `tests/support/*/*.rs` includes from unit tests, integration tests, and `benches/performance.rs`; downward `suites/*.rs` and `tests/suites/{contracts,allocations}.rs` -> `*/{contract,allocations,contracts_suite,allocations_suite}.rs`; and `benches/performance.rs` archive sources / layer directories. Production `src/` files (outside exact sibling `*_test.rs`), cross-crate escapes, `..` traversal smuggling, and arbitrary sibling `#[path]` attributes remain strictly refused.

# no-path-attribute 0.2.0

Native test and bench targets may register exact source-to-module paths from their approved work order.
