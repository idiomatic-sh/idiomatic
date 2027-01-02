# no-path-attribute 0.3.3

- Allow `benches/allocations/main.rs` to include crate-local `../../tests/support/*/*.rs` support factories (depth-matched with strict `..` traversal refusal).
- Remove obsolete `tests/suites/*/allocations.rs` and `tests/suites/*/allocations_suite.rs` arms now that allocation benchmarks live natively under `benches/allocations/`.
