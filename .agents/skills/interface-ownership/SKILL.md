---
name: interface-ownership
description: Apply dependency inversion, constructor injection and composition-root wiring when designing or reviewing Rust services, ports, adapters and executable collections in Ryo.
---

# Interface ownership

## Depend on contracts

Apply the dependency inversion principle (DIP) to all executable behavior across component boundaries, including nested domain logic. Both the consumer and the implementation depend on a trait shaped by the consumer’s needs. Keep adapter types out of consumer imports, fields, signatures, aliases and generic defaults.

Use dependency injection (DI) to supply the implementation. A constructor taking concrete `ryo_store::Stores` still couples the engine to the adapter. Accept `S: StoreFactory` or `E::Stores` with `type Stores: StoreFactory`. Switch backends by changing only the wiring.

## Compose at the edge

- The CLI and SDK each own a composition root. Delegate assembly to the edge’s `composition.rs`. Select implementations, configuration and lifetimes there. Workflows coordinate the injected ports. Tests and replays compose the same production path.
- Inject dependencies once through constructors or typed parts. Store them privately and use them through `self`. Give each component only what it needs. Ordinary operations receive call data. Keep configuration, service locators and globals out of them.
- For worker-local state, inject a factory bound at the edge. The worker may call `self.stores.worker(share)`. It cannot select a different backend. Require the root’s instrumentation kit on measured services, including when the root selects `Off`. Propagate it through factories and nested workers.

## Apply the contract by role

- Every `service.rs`, including a nested concept, provides a concrete `*Service` implementing its business trait. Call through the trait even with one implementation. Prefer static dispatch. Reuse a contract owned elsewhere when appropriate.
- Use cases implement inbound contracts. Adapters implement ports. Executable collection items implement the collection trait, including macro-generated items. Keep shared policy in the owner. Provide the selected kit through the constructed implementation or its bound worker.
- Pure private helpers can live beside the service. Keep plain data and declaration-only items passive. A free function must never bypass the contract or choose dependencies.

## Review the boundary

| Principle | Evidence to require |
|---|---|
| Dependency direction | Core compiles without adapter, provider, rule or benchmark crates. Providers stay independent of rules and benchmarks. |
| Interface segregation | Consumers need every operation they request. Split a capability when implementations would ignore inputs or stub methods. |
| Behavioral substitutability | Every implementation passes the same contract checks for results, ordering, errors and lifecycle. |
| Single responsibility | One owner decides shared policy. An adapter handles only its boundary-specific work. |
| Resource ownership | Identify who creates, shares, resets and releases each resource, including on failure. |

For example, the engine asks `StoreFactory` for worker storage. The edge chooses the backend, the factory creates the store on the owning thread, and the worker controls its lifetime. Run the same table contract against each backend.

## Keep one execution path

- Let callers own filters and requested output. Keep routing, caching, containment, lifecycle and error policy in the shared wrapper. Keep policy and hint parameters out of adapters.
- Restrict constructors and build validated values such as `ContainedPath` once at the boundary. Require them in every related port method. Report I/O, serialization and path failures through `Result`. Never turn a failure into `None` or a default value.
- Require one lifecycle trait method for scratch reset and shrink. The wrapper calls it on success and failure. Expose an optional capability explicitly through `Option<&dyn SubPort>` where dynamic dispatch is allowed. Never stub it with `NotApplicable`, `Unsupported` or a fake `Ok(empty)`. Require every parameter, field, dependency and return value in contracts we own. Use named outcomes for meaningful absence.
- Migrate callers and delete the old API. Leave no compatibility shims, forwarding re-exports, deprecated aliases, fallback stubs or parallel implementations of the same policy.

## Enforce the pattern

Use shared Tastemaker specs to discover roles and collaborator relationships without a dependency registry. Test with unfamiliar names. Reject missing traits, concrete dependencies, discarded inputs and per-call injection. Keep a passing case for ordinary data. Use compiled contracts for generated code and a live recorder test that fails when a child is disconnected.

Use one shared request constructor in production and tests. Ban test-only paths such as `needs = &[]` or `Unwanted`. Let fixtures choose the kit once. Every port’s `fixtures/contract.rs` must exercise every trait method on every implementation with real nonempty inputs, errors, security and containment cases, and high-water shrink checks. Never branch by adapter to skip assertions. Keep behavioral assertions separate from wiring and timing checks. See [Testing contracts](../testing-contracts/SKILL.md).
