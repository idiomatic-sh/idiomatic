## 0.1.3

Follow direct self calls through private inherent methods defined for the same type in the same source file. Helpers do not become benchmark entry points.

## 0.1.2

Trace calls through private service operation groups and require coverage of the methods implemented there.

Resolve explicit benchmark calls on uniquely imported local service traits against the crate library name, module and implementation. Follow each matching implementation when multiple services share a method name. Accept both `Trait::method` and `<T as Trait>::method` through an exact import. Follow qualified calls inside a reachable service, use case or collection item through the same implementation check. Resolve sibling interfaces for services, use cases and collection items. Ignore shadowed imports and calls confined to unit tests. A static call with a shared verb must identify the contract.

Follow calls through canonical collection items and include their implemented public contracts in the benchmark obligations. Test-only and disconnected item methods cannot supply coverage.

Require benchmark coverage of production methods. Exclude unit-only declarations and calls from the benchmark routes. For local contracts the port declares the benchmark surface. Rust checks that implementation guards agree.

## 0.1.1

Check method calls and static invocations from benchmark sources. Follow calls through methods of an unambiguous service or use case contract in the same crate. Multiple implementations can satisfy the same contract. Module names, bindings and function references alone no longer count.

Keep caller-selected implementations behind the contracts owned by their consumers.

# replay-covers-interface-methods

## 0.1.0

New. In any crate that contains at least one `benches/**/*.rs` file, verifies that every method declared on a service trait in `src/**/interface.rs` that is implemented in the same crate's `src/**/service.rs` or `src/**/use_case.rs` is exercised in `benches/**/*.rs`. Pure handle/port traits not implemented by the crate's own services and crates without `benches/` are excluded.
