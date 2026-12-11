---
name: enforce-with-tools
description: Turn missed conventions, manual checks, or review findings into permanent automated enforcement.
---

# Enforce with tools

When a pattern drifts or has to be checked by hand, automate the class of check — don't promise to remember. Pick the strongest tool that fits:

- **Compiler & types:** Make invalid states unrepresentable (newtypes, enums, visibility, sealed traits, `compile_fail` doctests).
- **`Cargo.toml` boundaries:** Enforce dependency direction physically — if a crate isn't listed, it can't be imported.
- **Tests:** Enforce behavioral, contract, allocation (`dhat`), and replay guarantees dynamically across every registered instance.
- **Lints (`clippy`, `dylint`, `cargo-deny`, `cargo-machete`):** Catch language-level, safety, and dependency hazards automatically.
- **Tastemaker (`idiomatic.arch`):** Enforce structural/AST/layout invariants across projects via shared specs — derive roles structurally (no hardcoded names or allowlist params), test rules adversarially with `tm validate`, bump versions cleanly, and separate hard invariants from soft guidelines.
- **Asymptote & CI:** Catch repo-wide drift, unparsed-artifact checks, and ratchet findings/perf floors monotonically.
- **Close gaps proactively:** After every PR, check for workarounds or tool friction and propose the fix.
