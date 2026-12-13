---
name: interface-ownership
description: Decide where data, operations and policy belong across Rust boundaries. Review Ryo traits, dependency inversion, constructor injection and composition roots.
---

# Interface ownership

**Can the edge swap implementations without changing the consumer?**

## Define the contract

Apply the dependency inversion principle (DIP) at every behavior boundary. Call through the smallest trait the consumer needs, even with one implementation. Reuse existing contracts and prefer static dispatch. Keep adapter types out of consumer fields, signatures, aliases, defaults and imports. Core stays independent of providers, rules and benchmarks. Providers stay independent of rules and benchmarks.

- Every `service.rs`, including nested concepts, defines a `*Service` implementing its business trait. Use cases implement inbound contracts, adapters implement ports, and executable items implement collection traits, including generated items.
- Keep pure helpers private. They cannot choose dependencies or bypass contracts. Data and declarations stay passive.

## Wire at the edge

Each CLI or SDK composition root selects implementations, settings, lifetimes and instruments in `composition.rs`. Keep handlers thin. Workflows coordinate injected ports.

Use dependency injection (DI) through constructors or typed parts. Store collaborators privately. Operations use `self` and take only call data. Never resolve dependencies through globals or service locators. Require the selected kit, even `Off`, through nested components or their bound workers. Never substitute a default, `None` or a fresh recorder.

For example, the engine accepts `S: StoreFactory`. Taking concrete `ryo_store::Stores` would lock in the backend. The edge binds the factory. The worker calls `self.stores.worker(share)` and owns the store until release. Use bound factories for per-file state too.

## Keep one owner

- Callers choose filters and output. The shared wrapper owns routing, gating, caching, containment, errors and lifecycle. Adapters perform leaf operations without policy hints. The wrapper calls one scratch reset-and-shrink trait method on success and failure.
- Restrict constructors. Validate values like `ContainedPath` once and require them across related methods. Return I/O, serialization and path errors through `Result`. Never swallow failures as absence or defaults.
- Require every input, field, dependency and result in contracts we own. Name meaningful absence. Split optional capabilities into smaller traits, using `Option<&dyn SubPort>` where allowed. Reject ignored inputs and stubs such as `NotApplicable`, `Unsupported` or a fake `Ok(empty)`.
- Migrate all callers and delete obsolete APIs, shims, aliases, forwarding exports and duplicate policy.

Use [enforcement](../enforce-with-tools/SKILL.md) for structural checks and [contract tests](../testing-contracts/SKILL.md) to prove substitutability and wiring.
