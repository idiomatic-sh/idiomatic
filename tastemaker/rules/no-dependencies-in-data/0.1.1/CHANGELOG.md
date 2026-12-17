# no-dependencies-in-data

## 0.1.1

Replace the configured `dependencies` parameter, name-suffix shortcuts (`*Service`, `*Adapter`, `*UseCase`, `*UseCaseImpl`, `*Factory`, `*Item`, `*ServicePort`, `*Reader`, `*Writer`), and the hardcoded `Instruments` exemption with structural detection of retained behavior, component ownership, and interior-mutability state:

- Identify active behavior traits structurally from declared trait methods and behavioral supertraits (excluding passive standard value, conversion, operator, formatting, error, iteration, and marker traits) plus external non-passive traits.
- Flag concrete records with production non-blanket implementations of active traits (including reference receivers like `impl Trait for &mut T`), exported records declared in implementation files (`service.rs`, `adapter.rs`, `use_case.rs`, `item.rs`), callables (`Fn*`, `AsyncFn*`), and `fn` pointer types.
- Detect mutable interior-mutability and synchronization state (`Mutex`, `RwLock`, `RefCell`, `Cell`, `UnsafeCell`, `SyncUnsafeCell`, `Condvar`) directly on data records, operation input records, and direct operation parameters without cascading through downstream read-only record borrows, while preserving write-once lazy memoization (`OnceLock`, `OnceCell`, `LazyLock`, `LazyCell`), lock-free `Atomic*` fields, and domain types named `Cell` (only matching `Cell` with generic arguments or `std::`/`core::`/`alloc::` paths).
- Exclude `#[cfg(test)] mod` files structurally alongside `**/fixtures/**`, `**/tests/**`, `**/benches/**`, and `**/*_test.rs`.
- Prevent explicit `std::`/`core::`/`alloc::` imports from being shadowed by local private records sharing the same leaf name.
- Propagate behavior dependencies across records and operations and through foreign private generic storage slots, while continuing to exempt `PhantomData` markers, passive traits, exclusive `&mut` session state, interface method return views, adapter-private wrappers, and file-private helpers inside implementation modules.

## 0.1.0

Recognize an opaque exclusive loan to a service session constructor. Exposed fields and public construction retain the data check. Operation inputs always retain it.

Follow borrowed behavior through generic records. Match type positions across const parameters, substitute omitted arguments and respect explicit overrides. Resolve trait names in their defining modules to distinguish passive data from services.

Exclude mandatory test guards and their descendants before resolving operation inputs, imports and owner implementations. Keep mixed alternatives and negated test guards eligible.

Check operation input records for stored collaborators and callbacks. Follow aliases, enum payloads, transparent wrappers, generic storage positions and associated type constraints within a Rust source root.

Follow private generic slots across crates for named and anonymous callbacks and ports. Preserve opaque kit bounds and distinguish passive item data from executable collection items.

Follow callbacks and collaborators through passive trait arguments, associated type equalities and bounds, and unfamiliar containers. Respect resolved storage positions, phantom markers and opaque instrumentation slots. Check named types inside anonymous iterator bounds.

Treat a Reader or Writer as an implementation owner only when a production service port implementation resolves to that record. Continue to reject owners passed inside operation inputs.
