---
name: enforce-with-tools
description: Turn missed conventions, manual checks, or review findings into permanent automated enforcement.
---

# Enforce with tools

## Start from Tastemaker

1. Run `tm explain <path>` from the product root to find the governing spec and role. Follow the existing architecture for every instance.
2. Run `tm scaffold <entry> --at <directory>` with the needed `--set name=value` arguments. Scaffold optional children explicitly. For existing files, render in a disposable workspace and compare. Fill in behavior, tests and composition-root wiring. Keep generated structure intact.
3. When a pattern repeats or a scaffold is missing or wrong, fix the shared assets first. The spec discovers instances, the template prints the structure and the rule rejects drift. Avoid per-instance registrations and exceptions.
4. Run `tm validate`, scaffold a fresh instance, check the generated code with `tm check` and compile and test the filled implementation. Prove that the shared rule rejects a representative violation. Run the same Asymptote checks as CI.

For example, after generating the parent in `projects/ryo`, place an optional workflow use case or SDK entry with the matching command.

```sh
tm scaffold idiomatic.arch/use-case --at crates/workflows/query/src/inbound/use_cases/run
tm scaffold idiomatic.arch/entry --at crates/edges/sdk/src/resources/queries/run
```

## Choose the enforcement layer

- **Compiler & types:** Make invalid states unrepresentable — narrow leaf traits driven by one concrete wrapper, private-constructor capability newtypes (`ContainedPath`, `RepoPath`, `ManifestPlan`), mandatory lifecycle trait bounds (`WorkerScratch`), sealed traits, and `compile_fail` doctests.
- **Crate boundaries** enforce the dependency inversion principle (DIP). Keep concrete adapters out of consumer manifests. Check dependency injection (DI) separately. Only the composition root binds implementations to contracts. See [Interface ownership](../interface-ownership/SKILL.md).
- **Tests:** Share ONE production request constructor between engine and tests so contract, allocation (`dhat`), and replay tests exercise the exact production path. Every port's `fixtures/contract.rs` must cover **every** method on real workloads and error/security edges with zero adapter-masking branches.
- **Lints (`clippy`, `dylint`, `cargo-deny`, `cargo-machete`):** Catch language-level, safety, and dependency hazards automatically.
- **Tastemaker (`idiomatic.arch`):** Enforce structural/AST/layout invariants across all products via shared specs — derive roles structurally (no hardcoded names or allowlist params), reject silent error swallowing (`no-ok-on-result`, `no-unwrap-or-default`), flag half-migrated `_`-ignored port parameters, test rules adversarially with `tm validate`, bump versions cleanly, and separate hard invariants from soft guidelines.
- For dependency rules, use unfamiliar names and prove rejection of missing trait implementations, concrete defaults, discarded dependencies and per-call injection. Preserve ordinary request data. Check generated code with compiled contracts.
- **Asymptote & CI:** Catch repo-wide drift, unparsed-artifact checks, and ratchet findings/perf floors monotonically.
- **Close gaps proactively:** After every PR, check for workarounds, tool friction, or policy duplicated across adapters, and pull it up into the abstraction + automated tooling.
