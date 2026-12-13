---
name: enforce-with-tools
description: Turn missed conventions, manual checks, or review findings into permanent automated enforcement.
---

# Enforce with tools

When a pattern drifts or has to be checked by hand, automate the class of check — don't promise to remember. Pick the strongest tool that fits:

- **Compiler & types:** Make invalid states unrepresentable — narrow leaf traits driven by one concrete wrapper, private-constructor capability newtypes (`ContainedPath`, `RepoPath`, `ManifestPlan`), mandatory lifecycle trait bounds (`WorkerScratch`), sealed traits, and `compile_fail` doctests.
- **Crate boundaries** enforce the dependency inversion principle (DIP). Keep concrete adapters out of consumer manifests. Check dependency injection (DI) separately. Only the composition root binds implementations to contracts. See [Interface ownership](../interface-ownership/SKILL.md).
- **Tests:** Share ONE production request constructor between engine and tests so contract, allocation (`dhat`), and replay tests exercise the exact production path. Every port's `fixtures/contract.rs` must cover **every** method on real workloads and error/security edges with zero adapter-masking branches.
- **Lints (`clippy`, `dylint`, `cargo-deny`, `cargo-machete`):** Catch language-level, safety, and dependency hazards automatically.
- **Tastemaker (`idiomatic.arch`):** Enforce structural/AST/layout invariants across all products via shared specs — derive roles structurally (no hardcoded names or allowlist params), reject silent error swallowing (`no-ok-on-result`, `no-unwrap-or-default`), flag half-migrated `_`-ignored port parameters, test rules adversarially with `tm validate`, bump versions cleanly, and separate hard invariants from soft guidelines.
- For dependency rules, use unfamiliar names and prove rejection of missing trait implementations, concrete defaults, discarded dependencies and per-call injection. Preserve ordinary request data. Check generated code with compiled contracts.
- **Asymptote & CI:** Catch repo-wide drift, unparsed-artifact checks, and ratchet findings/perf floors monotonically.
- **Close gaps proactively:** After every PR, check for workarounds, tool friction, or policy duplicated across adapters, and pull it up into the abstraction + automated tooling.
