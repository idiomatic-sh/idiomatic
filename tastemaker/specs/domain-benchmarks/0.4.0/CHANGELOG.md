# domain-benchmarks 0.4.0

- Moved domain allocation benchmarks out of `tests/` into `benches/allocations/` (`benches/allocations/main.rs`, `benches/allocations/suites.rs`, `benches/allocations/suites/{concept}.rs`) declared via `[[bench]] name = "allocations" path = "benches/allocations/main.rs" harness = false`.
- Removed redundant `tests/suites/{concept}/allocations_suite.rs` wrapper shells and `#[path]` indirection for allocation suites.
- Updated `suite-targets`, `service-suites`, `suite-wiring`, `suite-test`, and `suite-tests@0.2.0` to govern `benches/allocations/` and emit Asymptote BMF samples with zero hardcoded non-zero ceilings.
