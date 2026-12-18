---
name: enforce-with-tools
description: Turn missed conventions, manual checks, or review findings into permanent automated enforcement.
---

# Enforce with tools

When a pattern drifts or has to be checked by hand, automate the class of check — don't promise to remember. Pick the strongest tool that fits:

- **Compiler & types:** Make invalid states unrepresentable — narrow leaf traits driven by one concrete wrapper, private-constructor capability newtypes (`ContainedPath`, `RepoPath`, `ManifestPlan`), mandatory lifecycle trait bounds (`WorkerScratch`), sealed traits, and `compile_fail` doctests.
- **`Cargo.toml` boundaries:** Enforce dependency direction physically — if a crate isn't listed, it can't be imported.
- **Tests:** Share ONE production request constructor between engine and tests so contract, allocation (`dhat`), and replay tests exercise the exact production path. Every port's `fixtures/contract.rs` must cover **every** method on real workloads and error/security edges with zero adapter-masking branches.
- **Lints (`clippy`, `dylint`, `cargo-deny`, `cargo-machete`):** Catch language-level, safety, and dependency hazards automatically.
- **Tastemaker (`idiomatic.arch`):** Enforce structural/AST/layout invariants across all products via shared specs — derive roles structurally (no hardcoded names or allowlist params), reject silent error swallowing (`no-ok-on-result`, `no-unwrap-or-default`), flag half-migrated `_`-ignored port parameters, test rules adversarially with `tm validate`, bump versions cleanly, and separate hard invariants from soft guidelines. For fast focused iteration on specific rules or checks, run `tm check --rule <id>` (repeatable; accepts full IDs like `idiomatic.arch/no-dependencies-in-data` or trailing segments like `module-cycles` or `service(service)#template`; rejects unknown rule names, filters a warm `check.store` on clean trees, and narrows execution on edits without writing partial results to `check.store`).
- **Asymptote & CI:** Catch repo-wide drift, unparsed-artifact checks, and ratchet findings/perf floors monotonically.
- **Close gaps proactively:** After every PR, check for workarounds, tool friction, or policy duplicated across adapters, and pull it up into the abstraction + automated tooling.

## Tastemaker cache across worktrees

`.tastemaker_cache/` holds `check.store`, `validate.store`, and `ryo/lint.store`. Cold scans over large workspaces (such as `projects/ryo`) are expensive, so treat cache warmth deliberately:

- **Reuse a warm worktree:** Prefer checking inside an existing warm worktree over spinning up cold scans in fresh checkouts.
- **Avoid concurrent cold scans across fresh worktrees:** Multiple cold `tm check` processes in separate fresh worktrees multiply CPU and wall time with zero shared work.
- **Serialize parallel incremental checks in a shared warm worktree:** When running parallel disjoint-crate incremental `tm check` invocations against one warm worktree, wrap them with `flock` (e.g. `flock /tmp/tm-check.lock tm check ...`) so concurrent atomic store writes do not overwrite each other (last writer wins).
- **Seed fresh worktrees via reflink copy:** With portable `check.store` (package files keyed by resolved `(package, relative_path)` and cache validity checked by content digest rather than mtime) and the **same `tm` binary** (stores are keyed by the executable hash; `validate.store` remains per-worktree for anonymous scenario packages), seed a new worktree in milliseconds with `rm -rf <new-worktree>/.tastemaker_cache && cp --reflink=auto -a <warm-worktree>/.tastemaker_cache <new-worktree>/` — the first `tm check` verifies content digests, hits `check.store` without re-linting, and refreshes file stamps for subsequent instant runs.
