## 0.2.6

Allow an SDK `src/resources/*/*/entry.rs` to construct and return a private local handle struct implementing a returned consumer handle trait declared in its adjacent `interface.rs`, while continuing to reject external collaborators and component-owned services.

## 0.2.5

Authorize closed edge-crate factories placed by `cli` and `sdk` cleanly without weakening domain, workflow, or cross-crate checks: `cli`'s `src/output/render/factory.rs` may construct its `src/output/render/adapters/*/adapter.rs` and same-file `RenderOutboundPort` adapters inside `pub(crate)` opaque-return builders, and a `cli`/`sdk` crate's root `src/factory.rs` may construct same-crate collaborators that do not have their own placed component factory (`runner-service`, `render-adapter`, `command`, `entry`), while still rejecting cross-crate collaborators and component-owned implementations.

## 0.2.4

Detect concrete collaborators structurally via non-standard behavior trait implementations (including locally declared stdlib-named implementors) and traitless structs retaining collaborator, generic/qualified `Fn*` callback, or mutable interior-mutability fields (`Mutex`, `RwLock`, `RefCell`, `UnsafeCell`, `SyncUnsafeCell`, `Condvar`, and `std`/`core` or non-local generic `Cell<T>`, while preserving write-once `OnceLock`/`OnceCell`/`LazyLock`/`LazyCell` and `Atomic*`), replacing `param concrete` name lists. Resolve Cargo `[lib] name` and normal package dependencies for cross-crate checks, scope field-to-collaborator propagation by target prefix and package reachability, authorize inherent-impl-free constructor parameter bundles only directly inside sibling component `factory::new` via `super::<module>::<Type>`, exclude out-of-line `#[cfg(test)] mod` files structurally (preserving competing production module declarations), and resolve opaque factory trait aliases.

## 0.2.3

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.2.2

Attribute concrete selections in macro arguments to the calling scope. Resolve imported implementations and preserve calls on injected values.

## 0.2.1

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

# component-construction-at-root 0.2.0

Check associated items selected on concrete collaborators regardless of constructor spelling.

# component-construction-at-root

## 0.1.0

Exclude nested mandatory test guards using Rust cfg syntax. Preserve mixed alternatives and negative guards. Ignore test-only import aliases.

Check construction of concrete service, adapter and use case dependencies at production call sites.
