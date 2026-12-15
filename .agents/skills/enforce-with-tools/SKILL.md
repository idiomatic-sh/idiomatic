---
name: enforce-with-tools
description: Write or revise Tastemaker specs, templates and rules. Automate missed conventions, manual checks and review findings.
---

# Enforce with tools

## Start from Tastemaker

1. Run `tm explain <path>` from the product root to find the governing spec and role. Follow the existing architecture for every instance.
2. Run `tm scaffold <entry> --at <directory>` with the needed `--set name=value` arguments. Scaffold optional children explicitly. For existing files, render in a disposable workspace and compare. Fill in behavior, tests and composition-root wiring. Keep generated structure intact.
3. [Check the change](#fast-local-checks-and-full-verification), compile and test the filled instance. Use the same Asymptote checks locally and in CI.
4. If a pattern is missing, [fix the assets](#writing-tastemaker-specs-templates-and-rules), [prove the scaffold](#prove-the-scaffold-lifecycle) and inventory violations before migrating instances.
5. When TM exposes a bug or repeated friction, update the [Tastemaker feedback log](../../../tools/perf/e2e-gate/TASTEMAKER.md) in the same PR. Reuse the entry and include a reproduction, impact and verification. Fix confirmed bugs at their source immediately. Queue ergonomics for after Ryo.

## Writing Tastemaker specs, templates and rules

Use a closed design with required primitives by default. For each zero minimum or condition, name a valid domain instance that omits the feature. Allow variation only at that feature boundary, such as zero collections. Discover each present instance and require its complete shape, contracts and proofs. Reject alternate layouts. Prove absence is valid, then delete a required child and verify TM rejects it. Check the scaffold against the full composed workspace.

**Name the instance, fix the filenames.** Use `{concept}/<role>.rs` with fixed roles inside each discovered directory. A primitive plus its test already needs a directory. Use flat `{concept}.rs` only when the design always has exactly one file per instance. Require a matching directory for module declarations. Keep arbitrary names for input data only. Prove the composed spec rejects an unexpected source file and an unexpected data file outside fixture inputs.

**Specify how each role proves it works.** Include local tests, shared behavior checks, production wiring, replay inputs and independent expected results, profiling points and regression checks in the owning design. Scaffold required files and named blanks. Apply rules to every discovered instance, including nested ones. Keep tool configuration with its runner and make the spec require the relevant checks. A workspace scan alone cannot establish that an isolated instance is complete.

Generalize by default. Write each asset for every instance of the design, even when one crate exposed the gap. Tailor an asset to a particular project, crate or domain concept only when the user explicitly requests it.

- **Spec** — Own one design. Register its instance once and discover nested roles from the tree. Attach the obligations directly. Keep relationships between specs in their composition. For example, the same Rust CLI spec must serve any product without branching on its identity.
- **Template** — Give each file one owner. Generate and check its required declarations from one template. Derive names from the instance. Keep mandatory declarations outside generation-only branches. For a file placed with `min = 0`, put its first-write prompt inside `{% if scaffold | default(false) %}`. TM uses that signal when rendering an optional role. Test the parent scaffold with and without the role. Use the default `contains` for extensible files or `declarations` for an exact set. Scaffold in isolation. Leave domain-specific inputs, behavior, tests and wiring as named blanks. Use `compile_error!` for Rust blanks. Never invent dependencies, choose defaults or provide stubs such as `todo!()` or `unimplemented!()`. Verify that renaming a required declaration fails and a fresh render matches.
- **Rule** — Check every discovered instance by placement, declaration and implemented contract. Report each missing input at its source with a specific remedy. Reject bypasses such as deleting a required slot, hiding an implementation behind an alias or using a dummy body. Avoid per-instance lists and exceptions.

## Fast local checks and full verification

**Run focused checks per edit. Run one full local scan per integrated batch. Keep CI on every PR.** Work from the product root.

1. **Edit an asset.** Run `tm validate rule/<name> spec/<owner>` or `tm validate template/<name> spec/<owner>`. Include affected parent specs explicitly. For nested rules and templates, select their owning spec. In Ryo, `tm validate spec/language@` selects the language spec alone. Add `spec/language-crate@` to check its parent. Filters match substrings of `<package>/<kind>/<name>@<version>`. Check the version count and use full IDs to disambiguate. “Kept from an earlier run” means TM reused a cached proof.
2. **Check an instance.** Run the affected tests and `asymptote check --tool <id>` with the relevant tool IDs. `tm check <path>` filters reports and can still scan the whole workspace. For fast TM feedback, reuse a disposable copy with the same spec assignments, pins, parent files and dependencies. Before editing, compare the target’s findings and suppressions against the full scan by path, rule, message and count. Prove omissions fail, including a broken cross-file link. Restore the files and verify the baseline returns. Compare those edits with fresh scans on each checker version. Use fresh scans only while a cache bug is open. If results differ, restore missing context or rely on focused tests until integration.
3. **Integrate.** One owner runs `tm check` on a stable snapshot of the batch. It validates all definitions and checks actual files. Record the revision, findings and suppressions. Compare against the previous scan. Split a batch for diagnosis if needed. While it runs, continue independent work in other worktrees. Recheck the final snapshot if inputs changed.
4. **Verify each PR.** Run `tm validate` for all definitions before publishing asset changes. Confirm CI runs the full `tm check` on every PR (Ryo’s `pr` group includes it). Run the [same applicable Asymptote checks](../asymptote/SKILL.md) locally and in remote CI. Report pending or failed checks. Require the full scan and green CI before claiming compliance.

## Prove the scaffold lifecycle

Use native scenarios and a fresh scaffold in a disposable workspace.

1. **Unfilled** — Generate without a consumer or stand-ins. Require a specific `tm check` finding for each blank. Verify Rust rejects unfinished code for those blanks.
2. **Filled** — Wire real dependencies at the composition root. Require `tm check`, compilation and tests to pass. Reopen one required blank at a time and verify both TM and Rust reject it for the intended reason.
3. **Repeated** — Add a differently named sibling without editing the manifest. Verify the same enforcement and confirm scaffolding again preserves completed work.
4. **Enforced** — Delete a required test or replay, disconnect a measurement and supply a wrong answer. Show which check fails for each. Use TM scenarios for structural omissions and the same executable checks locally and in CI for behavior, instrumentation and performance.

## Choose the enforcement layer

- **Compiler & types:** Make invalid states unrepresentable — narrow leaf traits driven by one concrete wrapper, private-constructor capability newtypes (`ContainedPath`, `RepoPath`, `ManifestPlan`), mandatory lifecycle trait bounds (`WorkerScratch`), sealed traits, and `compile_fail` doctests.
- **Crate boundaries** enforce the dependency inversion principle (DIP). Keep concrete adapters out of consumer manifests. Check dependency injection (DI) separately. Only the composition root binds implementations to contracts. See [Interface ownership](../interface-ownership/SKILL.md).
- **Tests:** Share ONE production request constructor between engine and tests so contract, allocation (`dhat`), and replay tests exercise the exact production path. Every port's `fixtures/contract.rs` must cover **every** method on real workloads and error/security edges with zero adapter-masking branches.
- **Lints (`clippy`, `dylint`, `cargo-deny`, `cargo-machete`):** Catch language-level, safety, and dependency hazards automatically.
- **Tastemaker (`idiomatic.arch`):** Enforce structural/AST/layout invariants across all products via shared specs — derive roles structurally (no hardcoded names or allowlist params), reject silent error swallowing (`no-ok-on-result`, `no-unwrap-or-default`), flag half-migrated `_`-ignored port parameters, test rules adversarially with `tm validate`, bump versions cleanly, and separate hard invariants from soft guidelines.
- For dependency rules, use unfamiliar names and prove rejection of missing trait implementations, concrete defaults, discarded dependencies and per-call injection. Preserve ordinary request data. Check generated code with compiled contracts.
- **Asymptote & CI:** Catch repo-wide drift, unparsed-artifact checks, and ratchet findings/perf floors monotonically.
- **Review repeated code.** Codify common structural obligations in TM. Generate repeated wiring in the owning scaffold. Extract shared behavior only when the implementations own the same policy and must evolve together.
