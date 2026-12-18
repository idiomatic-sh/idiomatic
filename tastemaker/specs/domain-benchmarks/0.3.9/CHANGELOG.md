## 0.3.9

Unify `tests/support/{factory}/factory.rs` and bump `suite-tests` to `0.1.2`.

## 0.3.8

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.3.7

Keep generated bindings and contract checks aligned with the Rust module import rules.

## 0.3.6

Check isolated allocation test declarations against the matching custom Cargo target, active workload and registered group. Reject omitted workloads and mixed harnesses.

## 0.3.5

Give the exact scaffold command and concept capture for missing contract and allocation suites.

## 0.3.4

Use the crate-owned capture template for replay manifests. Render service replays, contracts and allocation tests. Check Cargo selection and module wiring.

# 0.3.3

Give each support builder its own capture so it cannot supply module names for a concept or a suite.

# 0.3.2

- Place `tests/suites/{subject}/{contracts,allocations}_suite.rs`, `tests/support.rs`, and `tests/support/{port:dir}.rs` as `part-module` shells checked by `test-group-namespace`, removing manual `unchecked` template overrides across domain crates.
