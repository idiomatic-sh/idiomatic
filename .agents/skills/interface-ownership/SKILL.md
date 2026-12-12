---
name: interface-ownership
description: Decide where data, decisions, and operations belong across a boundary, and when to invest in a shared interface.
---

# Interface ownership

Keep logic with the code that needs it, and give shared concepts a small interface for what callers actually share.

## Own the boundary

- **Caller** owns its filters, intermediate choices, and requested output fields.
- **Provider** owns its representation, invariants, and operations whose meaning holds across callers.
- Call concrete functions directly when they fit; introduce an interface only for operations callers actually share.

## Keep contracts complete and unified

- Make all parameters, fields, dependencies, and return values required in contracts we own. Model meaningful absence as a named domain outcome (e.g. `Pending | Settled(date)`), not sentinels or mode flags.
- Inject dependencies at construction from the composition root — never hide them in globals or service locators.
- Commit to **one unified execution path** — no optional dual backends or opt-in fast/slow modes that split built-in from user inputs.
- No compatibility shims, deprecated tombstones, or forwarding re-exports — update callers and delete the old API.

## Evolve interfaces systematically

- Before adding a method to a provider, name the caller and guarantee it needs; keep single-caller policy with that caller.
- Whenever you change one instance of a family (adapters, operators, workflows, checks), ask whether it is truly isolated or applies to every instance.
- If it applies across the family, invest in the owning interface contract first and enforce it dynamically across every registered instance via the contract suite.

For shared behavioral suites, per-instance regressions and replay enforcement, see [Testing contracts](../testing-contracts/SKILL.md).
