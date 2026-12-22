---
name: fix-at-source
description: Fix broken contracts, leaky interfaces, and tool bugs at their root as you encounter them, leaving one canonical path with zero workarounds or parallel paths.
---

# Fix at source

Never dance around broken code, leaky traits, or awkward abstractions, and never leave backdoors or multiple ways to do the same thing. When you design or refactor code, commit to **one single canonical approach** across the codebase and fix broken upstream boundaries at the source as you come across them.

## Non-negotiable rules

1. **One canonical approach across siblings.** When solving the same structural pattern across adapters, language providers, operators, or services (such as syntax readers, per-file scratch, note emission, or scoped sessions), design and apply **one** canonical pattern everywhere — never let parallel tasks invent three competing idioms (e.g., folding onto the reader in one adapter, adding a private self-session trait in another, and pushing adapter state into domain scratch in a third).
2. **Zero workarounds or backdoors.** Never game a rule or dodge a broken interface with clever tricks (such as swapping `Cell` to `Atomic*` on a `!Sync` data struct to slip past a lint, overloading a service's fields with `()` dummies to double as a session, adding a private single-impl trait solely for ceremony, or threading `worker: &'f W` into a passive data struct because an upstream callback forgot `&W`). Fix the actual owning design, contract, or rule at its source.
3. **Zero fallbacks and zero parallel paths — no exceptions.** Never leave two ways to do the same thing and never hide a "safety" or "conservative" fallback behind a new path:
   - No compatibility shims, deprecated re-exports, dual APIs, or "leave existing callers on the old path to avoid churn."
   - No slow-path fallbacks, whole-file `residual` or catch-all relational re-evaluators behind a trie/index, `Check`/`Probe`/`verify_empty` conservative escape hatches, disabled-optimization degraded modes, or prefilter wrappers sitting in front of a legacy loop.
   - Enforce this structurally: delete catch-all interpreters and fail loudly at compile or startup time on any unhandled construct so silent punt paths are impossible. Extend the canonical representation natively instead.
   - Update every caller and delete the superseded path.
4. **Replace conflicting architecture cleanly from scratch.** Never bolt a new algorithm or design onto conflicting legacy layers just to keep a diff small. When an existing layer contradicts the target design or invariant, replace and delete the conflicting layer cleanly instead of patching around it.
5. **Never ask permission to avoid fixing debt.** Do not offer a "clean fix vs. keep the broken contract to avoid churn" trade-off. Fixing the root cause cleanly as you go is the default.
6. **Leave every touched boundary cleaner than you found it.** When a defect is exposed during a refactor, review, or bug hunt — whether in a shared crate, a framework interface, a Tastemaker rule, or tooling — resolve it where it actually lives rather than papering over the symptom downstream.

## Workflow when you hit a broken abstraction

1. **Stop before writing a downstream workaround.** Ask: *why is this caller forced to do something awkward?*
2. **Trace to the owning boundary.** Identify the single trait, wrapper, type, spec, or tool that owns the responsibility.
3. **Fix it once at the source.** Change the contract so the right pattern is the only expressible pattern.
4. **Migrate all callers and delete the superseded path.** Confirm no dead shims, parallel variants, or duplicate helpers remain.
5. **Lock it in.** Back the fix with compiler types, contract tests, or Tastemaker checks so the workaround cannot creep back in.
