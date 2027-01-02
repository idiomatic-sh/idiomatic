# suite-tests 0.2.0

- Moved allocation benchmark suite discovery and Cargo target verification from `tests/allocations*` (`[[test]]`) to `benches/allocations/main.rs` and `benches/allocations/suites/{subject}.rs` (`[[bench]] name = "allocations" path = "benches/allocations/main.rs" harness = false`).
- Preserved contract test verification at `tests/suites/{subject}/contract.rs` under `[[test]] name = "contracts"`.
