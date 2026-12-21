---
name: interface-ownership
description: Decide where data, operations and policy belong across Rust boundaries. Review Ryo traits, dependency inversion, constructor injection and composition roots.
---

# Interface ownership

Follow the [Tastemaker scaffold workflow](../enforce-with-tools/SKILL.md#start-from-tastemaker) for every role. Keep the architecture in shared specs, templates and rules. The edge must be able to swap implementations without changing the consumer.

## Define the contract

Apply the dependency inversion principle (DIP) at every behavior boundary. Call through the smallest trait the consumer needs, even with one implementation. Reuse the owning contract across implementations. Use static dispatch through generics, associated types and `impl Trait`. Keep concrete adapter types out of consumer fields, signatures, aliases, defaults and imports. Core stays independent of providers, rules and benchmarks. Providers stay independent of rules and benchmarks.

- Name inbound contracts `*UseCase`, outbound contracts `*OutboundPort`, domain and application services (including callbacks) `*ServicePort`, and collection contracts `*Item`. Each `service.rs`, including nested concepts, defines a `*Service`. Outbound implementations end in `*Adapter`. Generated items follow the same contracts.
- **Name concepts, never tools, libraries, or infrastructure.** Infrastructure, libraries, and tools change, while the concept remains (for example, an API may move from FastAPI on ECS to Go on GCP Kubernetes while the capability it serves stays the same). Name modules, ports, services, workflows, CI suites, and jobs for the domain concept or capability they represent (such as `unit_test`, `fuzz`, `mutation`, `model_check`, `secrets`, `lint_architecture`, `diff`, `cache`) — never for the library, CLI, vendor, or infrastructure that happens to implement it today (never `asymptote`, `kani`, `cargo_fuzz`, `betterleaks`, `gitleaks`, `tm`, `github`, `sqlite`, `rayon`). Concrete tool, library, and infrastructure names belong strictly inside the adapter that implements the port (`adapters/<tool>/adapter.py` or `adapters/<tool>/adapter.rs`) and its composition root wiring.
- Keep pure helpers private. They cannot choose dependencies or bypass contracts. Data and declarations stay passive.

## Minimize the public surface

Expose the inbound trait, its request, report and typed failures, plus narrow construction. Flat domains expose immediate concept contracts. A domain adapter supplies an implementation through its consumer's contract. Keep nested service implementations, storage and outbound types private, including through aliases, generic arguments, re-exports and error variants.

Borrow call data or move buffers. Prefer producing the public result directly. Translate failures once and preserve categories, spans and source context. Check compiled API reachability and a real external caller. Compare allocation and timing at both the public entry and the inner replay.

## Wire at the edge

1. **Dependency inversion (DIP).** The consumer specifies the capability it needs. Its domain owns the shared trait and vocabulary. The provider depends on that contract and implements it. The domain must build without the adapter. A second trait with the same methods is a different contract.
2. **Dependency injection (DI).** The final caller selects implementations, typed settings, lifetimes and instruments. It passes instances to the crate’s `factory::new`. If the caller chooses a service, accept that service through its contract. Choosing the service’s client alone leaves the service fixed.
3. **Construction.** For domain and domain-adapter crates, forward every argument unchanged to `crate::<entry>::factory::new`. That private entry uses `pub(crate)`. Give each selectable dependency a reachable contract and `pub fn new` in its own factory. Keep implementations private. The factory binds direct collaborators once. No fallback, global lookup, mode switch, alternate constructor or new recorder. A grouping directory has no factory.
4. **Execution.** Store dependencies on the owner. Bind readers, writers, visitors and factories when building a worker or session. Bind reusable state at construction, even when a session only borrows it. Reserve types ending in `Scratch` or `WorkerState` and bindings named `scratch`, `*_scratch`, `worker_state` or `*_worker_state` for that role. Use these names consistently so TM can distinguish reusable state from plain buffers. Per-call inputs and output buffers can be borrowed. Operations take only runtime data. Never hide a dependency in a request.

In the [external caller example](../../../tools/perf/e2e-gate/specs/composition.md), the edge chooses both the archive and the weighing service.

```rust
let archive = storage::factory::new(source, position, kit.clone());
let operation = weighing::factory::new(archive, kit.clone());
let planner = atlas::factory::new(operation, kit);
let report = planner.plan(request)?;
```

Expose the contract through its owner’s public API. Never make an internal application or outbound module public to reach its constructor.

## Prove a swap

Test at the boundary that promises the choice. Use a separate caller crate to swap a public dependency. For a private collaborator, inject a second instance in its component test. Run the same production entry, fixture and independent expected results. Verify which implementation and recorder ran. A caller that imports an implementation must fail to compile.

For performance work, also compare exact findings and spans on a fixed workload and a one-file edit. Measure time and allocations. Keep the oracle in the harness.

## Keep one owner

- Callers choose filters and output. The shared wrapper owns routing, gating, caching, containment, errors and lifecycle. Adapters perform leaf operations without policy hints. The wrapper calls one scratch reset-and-shrink trait method on success and failure.
- Restrict constructors. Validate values like `ContainedPath` once and require them across related methods. Return I/O, serialization and path errors through `Result`. Never swallow failures as absence or defaults.
- Require every input, field, dependency and result in contracts we own. Name meaningful absence. Give each optional capability a small trait and bind it at construction. Keep capability selection out of operation parameters. Reject ignored inputs and stubs such as `NotApplicable`, `Unsupported` or a fake `Ok(empty)`.
- Migrate all callers and delete obsolete APIs, shims, aliases, forwarding exports and duplicate policy.

Use [enforcement](../enforce-with-tools/SKILL.md) for structural checks and [contract tests](../testing-contracts/SKILL.md) to prove substitutability and wiring.
