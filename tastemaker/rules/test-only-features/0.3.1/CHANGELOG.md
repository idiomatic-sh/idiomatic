## 0.3.1

- Rewrite SELECT concat() into tm 0.1.4-compatible WHERE comparisons.

# test-only-features 0.3.0

Match `features` entries with `glob_any` so products can enforce patterns like `*/fixtures` across every crate automatically without hardcoding an allowlist of every package name.

# test-only-features 0.2.0

Resolve Cargo dependency renames and workspace-inherited feature forwards when checking test-only features.
