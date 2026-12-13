# 0.3.2

- Place `tests/suites/{subject}/{contracts,allocations}_suite.rs`, `tests/support.rs`, and `tests/support/{port:dir}.rs` as `part-module` shells checked by `test-group-namespace`, removing manual `unchecked` template overrides across domain crates.
- Capture a test support builder by `subject` so the crate root cannot mistake its name for a source concept module.
