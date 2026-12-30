---
name: benchmark-correctness
description: >-
  Use when running, migrating, or auditing benchmark linter packs (Clippy,
  Oxlint, Ruff, etc.) and their `cases.toml` fixtures whenever a fixture
  conflicts with textbook language semantics or a pinned upstream linter bug.
---

# Benchmark Correctness & Upstream Bug Policy

## 1. Full Correctness Beats Bug-For-Bug Parity

- **Never bend Ryo's engine, RyoQL, or language adapters to imitate an upstream
  linter's bug.** Zero worklist-order hacks, zero rule-shaped exclusions, zero
  fixture-fitted queries.
- **No owner approval needed to be more correct.** When a benchmark fixture in
  `cases.toml` expects an objectively wrong result due to a bug in the pinned
  reference linter (Clippy, Oxlint, Ruff, etc.):
  1. **Verify the real language semantics first** (compile/run with `rustc`,
     Node/V8, `python3`, or trace the language spec — never guess, and confirm
     the failure is NOT a bug in our own code!).
  2. **Fix our own bugs first** if any part of the discrepancy is ours.
  3. **Update the buggy `cases.toml` fixture directly** to the true language
     semantics, with a concise 1-line comment above the case documenting the
     exact upstream linter version and bug.
  4. **Never loosen unrelated fixtures:** Only touch cases proven to be
     upstream linter bugs; keep all other `cases.toml` cases untouched, and
     check real-world corpus parity (Polars, VS Code, Django, etc.) explicitly.

## 2. Check Upstream `main` & Open Upstream PRs

- Whenever we confirm a bug in a benchmarked linter (Oxlint, Ruff, Clippy):
  1. **Check the linter's live `main` branch and open issues** right away.
  2. **If already fixed on `main`:** Record the upstream fix reference in the
     fixture comment (confirming our semantics match upstream's own fix).
  3. **If still live on `main`:** Log the minimal repro and file path in our
     upstream bug tracker (`upstream_linter_bugs.md`), and **submit a clean
     upstream PR (fix + regression test)** to the respective linter repository
     rather than only complaining or filing an issue.
