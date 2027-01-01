## 0.3.18

Allow an SDK `src/resources/*/*/entry.rs` to construct and return a private local handle struct implementing a returned consumer handle trait declared in its adjacent `interface.rs`, while continuing to reject external collaborators and component-owned services.

## 0.3.17

Count each tuple element once when checking a scoped handle's conversion. A handle can implement several traits and still borrow its owner through the first tuple element.

## 0.3.16

Authorize closed edge-crate factories placed by `cli` and `sdk` cleanly without weakening domain, workflow, or cross-crate checks: `cli`'s `src/output/render/factory.rs` may construct and name its `src/output/render/adapters/*/adapter.rs` and same-file `RenderOutboundPort` adapters inside `pub(crate)` opaque-return builders, and a `cli`/`sdk` crate's root `src/factory.rs` may construct and name same-crate collaborators that do not have their own placed component factory (`runner-service`, `render-adapter`, `command`, `entry`), while still rejecting cross-crate collaborators and component-owned implementations.

## 0.3.15

Replace `param roles` and type-name suffix fallbacks with structural role detection across non-standard behavior trait implementations (including locally declared stdlib-named implementors, excluding standard/serde/marker traits, generic wrappers, and blanket parameters) and traitless structs retaining collaborator, generic/qualified `Fn*` callback, or mutable interior-mutability fields (`Mutex`, `RwLock`, `RefCell`, `UnsafeCell`, `SyncUnsafeCell`, `Condvar`, and `std`/`core` or non-local generic `Cell<T>`, while preserving write-once `OnceLock`/`OnceCell`/`LazyLock`/`LazyCell` and `Atomic*`). Resolve Cargo `[lib] name` and normal package dependencies for cross-crate checks, scope field-to-collaborator propagation by target prefix and package reachability, authorize inherent-impl-free constructor parameter bundles only directly inside sibling component `factory::new` via `super::<module>::<Type>` (and non-construction type references in their declaring file), exclude out-of-line `#[cfg(test)] mod` files structurally (preserving competing production module declarations), and resolve opaque factory return trait aliases.

## 0.3.14

Allow a component factory to bind a lifetime-indexed session on a local owner. Require a sibling declaration, explicit imports, and the same lifetime on the borrowed session. Keep calls, foreign types, owned aliases and ordinary operations subject to the construction boundary.

## 0.3.13

Recognize a uniquely declared empty enum as an unavailable associated capability when the Cargo binding identifies its declaring package and every known role implementation resolves to that enum and uses receiver methods. Keep constructors, fields, nested arguments, conditional variants and ambiguous owners subject to the factory boundary.

## 0.3.12

Recognize collaborators implementing roles through shared, exclusive or parenthesized references. Stop at the outer nominal type.

Recognize a private reader that borrows a worker’s associated state. Follow the selected argument through the conversion into the reader constructor. Keep calls outside the component and concrete dependency inputs subject to the factory boundary.

## 0.3.11

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.3.10

Recognize private associated operations borrowing their worker through a local From conversion. Require a matching field, signatures, type arguments and lifetime. Continue checking other dependencies and direct construction.

## 0.3.9

Resolve local enum variants and private roles by their owning package. Keep public, unresolved and shadowed collaborator construction subject to the factory boundary.

## 0.3.8

Recognize associated results declared and returned in the same module, visible at most to its parent. Reject dependencies in parameters, generic bounds, where clauses, associated constants and receiverless results on the same resolved owner.

## 0.3.7

Attribute concrete selections in macro arguments to the calling scope. Resolve imported implementations and preserve calls on injected values.

## 0.3.6

Resolve unambiguous local records before attributing construction to an unrelated provider. Retain checks on external paths, imports, shadowing and actual role implementations.

## 0.3.5

Recognize a local operation in a lifetime-bearing associated type, its matching owner in the reverse implementation and the same owner in a forwarded visitor bound. Resolve both roles to declarations in one module and check the argument positions and owner specialization. Continue reporting concrete roles in other signatures, calls and aliases. Include associated type bindings in signature checks.

## 0.3.4

Distinguish explicitly imported local enum types and their declared variants from namesake roles in other crates. Require a unique library module path and preserve checks on constructors and ambiguous bindings.

## 0.3.3

Keep scoped type parameters and verified same-file enum variants distinct from concrete roles with the same name. Require lexical evidence for local imports and leave cross-file enum paths unresolved.

## 0.3.2

Distinguish trait bounds from same-named concrete roles while checking their arguments and associated type bindings.

## 0.3.1

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

# role-construction-at-root 0.3.0

Recognize constructors by their return type across aliases and owning wrappers. Check unresolved selections without maintaining a constructor name list.

## 0.2.0

Check receiverless factories in trait implementations too. Identify mandatory test predicates structurally through nested conjunctions and single-branch alternatives.

Detect conversion calls, explicit local types, casts, generic arguments and qualified selections. Recognize receiverless constructors returning `Arc<Self>`, `Box<Self>` or `Rc<Self>`. Exclude test-only declarations and calls guarded by `all(not(miri), test)`.

Check consumer signatures, fields, type aliases and generic defaults for concrete dependencies. Discover arbitrary role names in adapter and use case modules.

## 0.1.0

Discover concrete collaborator types from role implementations across the workspace and check their construction outside composition roots.
