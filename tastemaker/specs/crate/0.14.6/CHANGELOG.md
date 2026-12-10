## 0.14.6

- Replace RyoQL `in [...]` in domain-unit-cases with `glob_any` for published tm 0.1.4 compatibility.

# crate 0.14.5

- Place optional standard test/bench/API roles (`api.txt`, `tests/fit.rs`, `tests/check.*`, `tests/features/*.feature`, `tests/support/**`, `tests/suites/**`, `benches/fixtures.rs`, `benches/archive/sources/**`) in `crate`.
- Guard `tracing-chrome` and `pub mod timings` by `present["cli-timings"]` for injected CLIs, accept `pub(crate)` internal CLI modules (`edge`, `outcome`, `output`), and accept `pub(crate)` in `cases.rs`.

# crate 0.14.4

Discover feature files in the two signed flat domain test layouts. Both layouts check all scenarios and expanded examples and verify the number of executed steps.
