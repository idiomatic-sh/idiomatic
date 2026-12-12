---
name: interface-ownership
description: Decide where data, decisions, and operations belong across a boundary, and enforce single-path design with compiler-checked Rust patterns.
---

# Interface ownership

Keep logic with the code that needs it, and give shared concepts a small interface for what callers actually share.

## The abstraction drives; adapters plug in only leaf primitives

- **Wrapper / abstraction** owns 100% of the driving logic, routing, gating, lifecycle, containment, caching, and error policy — **ONCE**.
- **Adapters** plug in ONLY the tiniest leaf-specific primitives (e.g., *"which paths do I recognize?"*, *"parse these bytes into a `FileTree`"*, *"fill this one relation"*).
- **Never leak policy or hint parameters down to adapters.** If an implementor shouldn't have a choice, delete the parameter from the trait — never hand `needs`, `naming`, `demand`, or raw unvalidated paths to N implementors and hope they agree.
- **Caller** owns its filters, intermediate choices, and requested output fields; call concrete functions directly when no shared boundary exists.

## Rust patterns that necessarily enforce one path

1. **Template-method wrapper over a narrow leaf trait:** Put routing (`Detected` vs `Named`), gating (`wanted` intersection), lifecycle, and error mapping in one concrete wrapper (e.g., `TypedWalkReader::visit`, `ProjectEngine::project`) that calls a minimal leaf trait (`recognizes(path)`, `walk(bytes, writer)`).
2. **Parse, don't validate — private-constructor capability newtypes:** Construct validated proofs ONCE at the boundary (`ContainedPath`, `RepoPath`, `VersionText`, `ManifestPlan`) and make every port method accept the proof. No sibling method can forget a check (e.g., `stats()`/`digests()` bypassing `read()`'s containment).
3. **Mandatory lifecycle trait bounds:** Bind reusable scratch to an explicit trait (`type Scratch: WorkerScratch` with `fn reset(&mut self, cap: ScratchCap)`) and invoke it unconditionally from the wrapper on every return path (including `Err`). Never split `clear()` vs `clear_and_shrink()`.
4. **Static capabilities / `Option<&dyn SubPort>` over runtime stubs:** Model optional capabilities statically instead of asking non-supporting adapters to hand-write `NotApplicable` / `Unsupported` / fake `Ok(empty)` stubs that drift across siblings.
5. **Fallible boundaries, zero silent defaults:** I/O, serialization, path-joining, and security boundaries return `Result` — never infallible types or `Option`s that pressure callers into `.unwrap_or_default()` (silently wiping locks, corrupting stores, or rewriting `..` escapes to root).
6. **One shared request constructor + exhaustive contract tests:** Engine and tests construct requests through the exact same function (never `needs = &[]` / `Unwanted` test-only paths). Every port's `fixtures/contract.rs` exercises **every** trait method on real non-empty workloads, error/security edges, and high-water shrink — with zero adapter-masking `if` branches.

## Keep contracts complete and unified

- Make all parameters, fields, dependencies, and return values required in contracts we own. Model meaningful absence as a named domain outcome (e.g. `Pending | Settled(date)`), not sentinels or mode flags.
- Inject dependencies at construction from the composition root — never hide them in globals or service locators.
- Commit to **one unified execution path** — no optional dual backends, no opt-in fast/slow modes, no compatibility shims, deprecated tombstones, or forwarding re-exports. Update callers and delete the old API.

## Evolve interfaces systematically

- Before adding a parameter or method to a trait, ask: *can the wrapper do this once instead?* If yes, keep it out of the trait.
- Whenever you see `_param` ignored by most implementors, or N adapters repeating the same `if` check, stop and pull that policy up into the owning abstraction immediately.
- Whenever you change one instance of a family (adapters, operators, workflows, checks), enforce the invariant across every registered instance via the owning trait and shared contract suite.

For shared behavioral suites, per-instance regressions and replay enforcement, see [Testing contracts](../testing-contracts/SKILL.md).
