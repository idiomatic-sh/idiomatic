---
name: interface-ownership
description: Decide where data, decisions and operations belong across a Rust boundary. Apply constructor injection and edge composition to Ryo services, adapters and collections.
---

# Interface ownership

## Compose at the edge

The composition root selects concrete implementations, configuration and the instrumentation kit. Wire dependencies once through constructors or typed parts. Store them privately and use them through `self`. Ordinary operations take the data for that call. Keep kits and configuration out of operation parameters, globals and service locators.

Require the kit even when the root chooses `Off`. Propagate the root’s choice through nested services and workers. For per-file state, inject a factory that owns the kit. A worker calls `self.dictionaries.layer(base)`. A generic default, `None` or a new recorder inside the worker would silently replace that choice.

## Apply the contract by role

- Every `service.rs`, including a nested concept, provides a concrete `*Service` implementing its business trait. Call through the trait even with one implementation. Prefer static dispatch. Reuse a contract owned elsewhere when appropriate.
- Use cases implement inbound contracts. Adapters implement ports. Executable collection items implement the collection trait, including macro-generated items. Keep shared policy in the owner. Provide the selected kit through the constructed implementation or its bound worker.
- CLI and SDK own composition. Keep handlers thin by delegating assembly to their edge’s `composition.rs`. Workflows coordinate injected ports. Pure private helpers can live beside the service. Keep plain data and declaration-only items passive. A free function must never bypass the contract or choose dependencies.

## Keep one execution path

- Let the caller own filters and requested output. Put routing, gating, caching, containment, lifecycle and error policy in the shared wrapper. Give adapters only leaf operations. Keep policy and hint parameters out of adapters. Remove ignored hints and duplicated decisions across implementations.
- Restrict constructors and build validated values such as `ContainedPath` once at the boundary. Require them in every related port method. Report I/O, serialization and path failures through `Result`. Never turn a failure into `None` or a default value.
- Require one lifecycle trait method for scratch reset and shrink. The wrapper calls it on success and failure. Expose an optional capability explicitly through `Option<&dyn SubPort>` where dynamic dispatch is allowed. Never stub it with `NotApplicable`, `Unsupported` or a fake `Ok(empty)`. Require every parameter, field, dependency and return value in contracts we own. Use named outcomes for meaningful absence.
- Migrate callers and delete the old API. Leave no compatibility shims, forwarding re-exports, deprecated aliases, fallback stubs or parallel implementations of the same policy.

## Enforce the pattern

Enforce ownership through shared specs that discover roles. Test omissions and bypasses, including a missing trait implementation, a default collaborator and a kit passed per call. Verify generated implementations with compiled contracts. Exercise a real run with a distinctive recorder and prove disconnecting a child fails.

Use one shared request constructor in production and tests. Ban test-only paths such as `needs = &[]` or `Unwanted`. Let fixtures choose the kit once. Every port’s `fixtures/contract.rs` must exercise every trait method on every implementation with real nonempty inputs, errors, security and containment cases, and high-water shrink checks. Never branch by adapter to skip assertions. Keep behavioral assertions separate from wiring and timing checks. See [Testing contracts](../testing-contracts/SKILL.md).
