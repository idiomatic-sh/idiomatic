---
name: enforce-with-tools
description: Scaffold new components and migrate existing ones with Tastemaker. Write specs, templates and rules. Automate missed conventions, manual checks and review findings.
---

# Enforce with tools

## Start from Tastemaker

1. **Resolve the role.** From the product root, run `tm explain <path>` on the target or a sibling. Use the pinned entry that owns the whole component and its proofs.
2. **Generate before editing.** Run `tm scaffold <entry> --at <directory>` with `--set name=value` for each capture. Explicitly scaffold any optional children the instance needs. For a migration, use a disposable copy with the same manifests, assets and lockfiles. Move the old component out of the way **in the copy only**. TM skips existing files. Diff the generated tree against the original. A dry run only lists paths.
3. **Port behavior into the scaffold.** Fill the generated files in the copy, then transfer the completed replacement to the working tree. Preserve the generated roles. Wire the factory at the composition root. Inject dependencies through constructors. Operations take only runtime data. Carry over tests, instrumentation, replays and independently checked answers. If a required pattern is missing, [fix the assets](#writing-tastemaker-specs-templates-and-rules), [prove the scaffold](#prove-the-scaffold-lifecycle) and inventory violations before migrating.
4. **Replace the old path.** Switch wiring inside the owning crate, remove the superseded implementation and [verify the replacement in stages](#fast-local-checks-and-full-verification). Record the scaffold command and results in the PR.
5. When TM exposes a bug or repeated friction, update the [Tastemaker feedback log](../../../tools/perf/e2e-gate/TASTEMAKER.md) in the same PR. Reuse the entry and include a reproduction, impact and verification. Fix confirmed bugs at their source immediately. Track usability improvements separately.

## Writing Tastemaker specs, templates and rules

Use a closed design with required primitives by default. For each zero minimum or condition, name a valid domain instance that omits the feature. Allow variation only at that feature boundary, such as zero collections. Discover each present instance and require its complete shape, contracts and proofs. Reject alternate layouts. Prove absence is valid, then delete a required child and verify TM rejects it. Check the scaffold against the full composed workspace.

**Name the instance, fix the filenames.** Use `{concept}/<role>.rs` with fixed roles inside each discovered directory. A primitive plus its test already needs a directory. Use flat `{concept}.rs` only when the design always has exactly one file per instance. Require a matching directory for module declarations. Keep arbitrary names for input data only. Prove the composed spec rejects an unexpected source file and an unexpected data file outside fixture inputs.

**Specify how each role proves it works.** Include local tests, shared behavior checks, production wiring, replay inputs and independent expected results, profiling points and regression checks in the owning design. Scaffold required files and named blanks. Apply rules to every discovered instance, including nested ones. Keep tool configuration with its runner and make the spec require the relevant checks. A workspace scan alone cannot establish that an isolated instance is complete.

Generalize by default. Write each asset for every instance of the design, even when one crate exposed the gap. Tailor an asset to a particular project, crate or domain concept only when the user explicitly requests it.

- **Spec** — Own one design. Register its instance once and discover nested roles from the tree. Attach the obligations directly. Keep relationships between specs in their composition. For example, the same Rust CLI spec must serve any product without branching on its identity.
- **Template** — Give each file one owner. Generate and check its required declarations from one template. Derive names from the instance. Keep mandatory declarations outside generation-only branches. For a file placed with `min = 0`, put its first-write prompt inside `{% if scaffold | default(false) %}`. TM uses that signal when rendering an optional role. Test the parent scaffold with and without the role. Use the default `contains` for extensible files or `declarations` for an exact set. Scaffold in isolation. Leave domain-specific inputs, behavior, tests and wiring as named blanks. Use `compile_error!` for Rust blanks. Never invent dependencies, choose defaults or provide stubs such as `todo!()` or `unimplemented!()`. Verify that renaming a required declaration fails and a fresh render matches.
- **Rule** — Check every discovered instance by placement, declaration and implemented contract. Report each missing input at its source with a specific remedy. Reject bypasses such as deleting a required slot, hiding an implementation behind an alias or using a dummy body. Avoid per-instance lists and exceptions.

## Keep rules small

Give each rule one observable obligation, one diagnostic and one remedy. Compose independent checks in a reusable spec. Put general style and enforcement there. A template owns the files, required declarations and blanks for its role.

For tests, require the file, an active test and any required shared checker wiring separately. Use Rust traits for obligations shared by implementations. Run the suite and replays to check behavior. If equivalent code needs another branch for an assertion, helper or expected value, stop. Move the behavior into the executable suite. Prove the structural check rejects an omission and accepts equivalent spellings.

## Fast local checks and full verification

**Stay in the no-compile loop until TM is clear for the crate.** Group findings by cause. Split independent work across worktrees with one owner per change. Keep editing while slower checks run. A progress commit does not restart the full suite.

| When | Run from the product root |
|---|---|
| Rule or template edit | `tm validate rule/<name>@ spec/<owner>@` or `tm validate template/<name>@ spec/<owner>@`. Include affected parents explicitly. Select the owning spec for nested assets. |
| Implementation edits | Check the affected roles in a verified reduced TM workspace. Compare new and resolved findings. Repeat across related instances. Use the configured formatter. |
| While findings remain | Select [TM alone or the no-compile group](../asymptote/SKILL.md#when-to-run-checks). Compile early only to resolve a specific blocker. Explain why and scope that check narrowly. |
| Crate checkpoint | One owner runs `tm --json check` on a clean, fixed commit. Record the SHA, tool version, exit status, findings, suppressions and delta. Once the crate has zero findings and suppressions, run its complete checks, Clippy, replays, allocation checks and review on that revision. |
| Every PR | Validate all definitions with `tm validate` before publishing asset changes. Run matching local and remote checks. Confirm CI runs full TM. Report pending or failed checks. Require a full scan and green CI on the same head for compliance. |

**While the scan runs**, leave its worktree untouched. Continue independent work elsewhere. Use separate target directories for concurrent builds at the crate checkpoint. Share results by commit. Split failures for diagnosis, recheck changed inputs and include fixes in the next integrated scan.

**Check the selection.** Validation filters match substrings of `<package>/<kind>/<name>@<version>`. Selecting a child spec does not select its parent. Check version counts and use full IDs to disambiguate. Report cached proofs (“kept from an earlier run”) separately from fresh ones.

**Select packages before compiling.** For one crate run `cargo nextest run --locked --all-features --no-tests=fail -p <package>`. Add `-E` for one test. Run the package’s doctests with `cargo test --locked --all-features -p <package> --doc`. Inspect the manifest before running a check. A test filter such as `--workspace -E` can still build unrelated test binaries.

**Keep the integration check.** A package build can resolve different Cargo features even when Nextest selects identical tests. Use the focused result for feedback. Run the configured Asymptote checks on the integrated snapshot before claiming coverage.

**Use the quickest valid check.** Run `tm check <path>` from the same worktree across edits. Keep its cache. TM filters the report. Starting with 0.1.10, it can reuse verified results across paths. A cold run, changed rules or missing records can require wider analysis. Cross-file dependencies still count. Check cache behavior with `--timings` before assuming a scoped run costs less. Asymptote’s `--tool tastemaker` runs a full check. At the [repository root](../../../asymptote.toml), it can select multiple products. For repository-only checks, run `asymptote check --root . --groups repository,repository-check` from the repository root.

**Verify a reduced workspace before trusting it.** Preserve assignments, pins, parents and dependencies in a disposable copy. Match findings and suppressions to the full baseline by path, rule, message and count. Break required inputs and a cross-file link, verify rejection, restore and reproduce the baseline. Repeat against fresh scans per checker version. Use only fresh scans during a cache bug. If results differ, restore missing context or rely on focused tests until integration.

## Prove the scaffold lifecycle

Write temporary guidance as `// tastemaker-delete: <instruction>` using the target language’s comment delimiter. Complete it and remove the comment. Use `// tastemaker-ignore[package/rule]: <reason>` only for a permitted exception. Never suppress a required slot.

Use native scenarios and a fresh scaffold in a disposable workspace.

1. **Unfilled** — Generate without a consumer or stand-ins. Require a specific `tm check` finding for each blank. Verify Rust rejects unfinished code for those blanks.
2. **Filled** — Wire real dependencies at the composition root. Require `tm check`, compilation and tests to pass. Reopen one required blank at a time and verify both TM and Rust reject it for the intended reason.
3. **Repeated** — Add a differently named sibling without editing the manifest. Verify the same enforcement and confirm scaffolding again preserves completed work.
4. **Enforced** — Delete a required test or replay, disconnect a measurement and supply a wrong answer. Show which check fails for each. Use TM scenarios for structural omissions and the same executable checks locally and in CI for behavior, instrumentation and performance.

## Choose the enforcement layer

- **Compiler & types:** Make invalid states unrepresentable — narrow leaf traits driven by one concrete wrapper, private-constructor capability newtypes (`ContainedPath`, `RepoPath`, `ManifestPlan`), mandatory lifecycle trait bounds (`WorkerScratch`), sealed traits, and `compile_fail` doctests.
- **Crate boundaries** enforce the dependency inversion principle (DIP). Keep concrete adapters out of consumer manifests. Check dependency injection (DI) separately. Only the composition root binds implementations to contracts. See [Interface ownership](../interface-ownership/SKILL.md).
- **Tests:** Share ONE production request constructor between engine and tests so contract, allocation (`dhat`), and replay tests exercise the exact production path. Every port's `fixtures/contract.rs` must cover **every** method on real workloads and error/security edges with zero adapter-masking branches.
- **Lints (`clippy`, `dylint`, `cargo-deny`, native Cargo `unused_dependencies`):** Catch language-level, safety, and dependency hazards automatically.
- **Tastemaker (`idiomatic.arch`):** Enforce structural/AST/layout invariants across all products via shared specs — derive roles structurally (no hardcoded names or allowlist params), reject silent error swallowing (`no-ok-on-result`, `no-unwrap-or-default`), flag half-migrated `_`-ignored port parameters, test rules adversarially with `tm validate`, bump versions cleanly, and separate hard invariants from soft guidelines. For fast focused iteration on specific rules or checks, run `tm check --rule <id>` (repeatable; accepts full IDs like `idiomatic.arch/no-dependencies-in-data` or trailing segments like `module-cycles` or `service(service)#template`; rejects unknown rule names, filters a warm `check.store` on clean trees, and narrows execution on edits without writing partial results to `check.store`).
- For dependency rules, use unfamiliar names and prove rejection of missing trait implementations, concrete defaults, discarded dependencies and per-call injection. Preserve ordinary request data. Check generated code with compiled contracts.
- **Asymptote & CI:** Catch repo-wide drift, unparsed-artifact checks, and ratchet findings/perf floors monotonically.
- **No ad-hoc Python/shell side-checkers:** Never write Python or shell scripts that parse Rust source, scrape `tm explain` output, inspect `Cargo.toml` / `rustdoc` JSON for architecture/boundary/contract rules, or wrap Rust test/replay suites. Structural, layout, and boundary invariants belong in **Tastemaker**; type, compile, contract, and replay proofs belong in **Rust** (`rustc`, `cargo`, workspace crates). Only keep thin CI transport/format glue (e.g. JUnit/SARIF/BMF adapters, affected-crate selection, external tool installers).
- **Close gaps proactively:** After every PR, check for workarounds, tool friction, or policy duplicated across adapters, and pull it up into the abstraction + automated tooling. Codify common structural obligations in TM, generate repeated wiring in the owning scaffold, and extract shared behavior only when implementations own the same policy and must evolve together.

## Tastemaker cache across worktrees

`.tastemaker_cache/` holds `check.store`, `validate.store`, and `ryo/lint.store`. Cold scans over large workspaces (such as `projects/ryo`) are expensive, so treat cache warmth deliberately:

- **Reuse a warm worktree:** Prefer checking inside an existing warm worktree over spinning up cold scans in fresh checkouts.
- **Avoid concurrent cold scans across fresh worktrees:** Multiple cold `tm check` processes in separate fresh worktrees multiply CPU and wall time with zero shared work.
- **Serialize parallel incremental checks in a shared warm worktree:** When running parallel disjoint-crate incremental `tm check` invocations against one warm worktree, wrap them with `flock` (e.g. `flock /tmp/tm-check.lock tm check ...`) so concurrent atomic store writes do not overwrite each other (last writer wins).
- **Seed fresh worktrees via reflink copy:** With portable `check.store` (package files keyed by resolved `(package, relative_path)` and cache validity checked by content digest rather than mtime) and the **same `tm` binary** (stores are keyed by the executable hash; `validate.store` remains per-worktree for anonymous scenario packages), seed a new worktree in milliseconds with `rm -rf <new-worktree>/.tastemaker_cache && cp --reflink=auto -a <warm-worktree>/.tastemaker_cache <new-worktree>/` — the first `tm check` verifies content digests, hits `check.store` without re-linting, and refreshes file stamps for subsequent instant runs.
