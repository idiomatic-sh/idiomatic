---
name: interface-ownership
description: Decide where data, operations and policy belong across Rust boundaries. Review Ryo traits, dependency inversion, constructor injection and composition roots.
---

# Interface ownership

Follow the [Tastemaker scaffold workflow](../enforce-with-tools/SKILL.md#start-from-tastemaker) for every role. Keep the architecture in shared specs, templates and rules. The edge must be able to swap implementations without changing the consumer.

## Define the contract

Apply the dependency inversion principle (DIP) at every behavior boundary. Call through the smallest trait the consumer needs, even with one implementation. Reuse existing contracts and prefer static dispatch. Keep adapter types out of consumer fields, signatures, aliases, defaults and imports. Core stays independent of providers, rules and benchmarks. Providers stay independent of rules and benchmarks.

- Name inbound contracts `*UseCase`, outbound contracts `*OutboundPort`, internal behavior (including callbacks) `*ServicePort`, and collection contracts `*Item`. Each `service.rs`, including nested concepts, defines a `*Service`. Outbound implementations end in `*Adapter`. Generated items follow the same contracts.
- Keep pure helpers private. They cannot choose dependencies or bypass contracts. Data and declarations stay passive.

## Minimize the public surface

Expose the inbound trait, its request, report and typed failures, plus narrow construction. Flat domains expose immediate concept contracts. A domain adapter supplies an implementation through its consumer's contract. Keep nested services, storage and outbound types private, including through aliases, generic arguments, re-exports and error variants.

Borrow call data or move buffers. Prefer producing the public result directly. Translate failures once and preserve categories, spans and source context. Check compiled API reachability and a real external caller. Compare allocation and timing at both the public entry and the inner replay.

## Wire at the edge

Each CLI or SDK composition root selects implementations, settings, lifetimes and instruments in `composition.rs`. Pass these choices to the crate’s sole public `factory::new`. Each injectable component exposes a crate-private `factory::new` returning its contract. Keep the implementation module private. A factory may bind the caller’s choices and may never substitute its own. Use static dispatch and nominal settings. Each constructor receives its direct collaborators. The application service can own the outbound port while the inbound use case owns only the application service and its instruments.

Use dependency injection (DI) through constructors or typed parts. Store collaborators privately. Operations use `self` and take only call data. Never resolve dependencies through globals or service locators. Require the selected kit, even `Off`, through nested components or their bound workers. Never substitute a default, `None` or a fresh recorder.

Bind readers, writers, visitors and factories when building the worker or session. Keep reusable scratch on its owner. Pass only runtime values to operations. Never hide a dependency inside a request. Test the shared rule once per structural pattern and let Tastemaker discover instances.

## Prove a swap

Change one binding at the edge. Run the same production entry on a small fixed workload and a one-file edit. Verify the chosen component ran, compare exact results and spans to an independent expectation, and measure time and allocations. Switching implementations or observers must leave consumers and the workload unchanged. Keep the oracle in the harness.

## Keep one owner

- Callers choose filters and output. The shared wrapper owns routing, gating, caching, containment, errors and lifecycle. Adapters perform leaf operations without policy hints. The wrapper calls one scratch reset-and-shrink trait method on success and failure.
- Restrict constructors. Validate values like `ContainedPath` once and require them across related methods. Return I/O, serialization and path errors through `Result`. Never swallow failures as absence or defaults.
- Require every input, field, dependency and result in contracts we own. Name meaningful absence. Give each optional capability a small trait and bind it at construction. Keep capability selection out of operation parameters. Reject ignored inputs and stubs such as `NotApplicable`, `Unsupported` or a fake `Ok(empty)`.
- Migrate all callers and delete obsolete APIs, shims, aliases, forwarding exports and duplicate policy.

Use [enforcement](../enforce-with-tools/SKILL.md) for structural checks and [contract tests](../testing-contracts/SKILL.md) to prove substitutability and wiring.
