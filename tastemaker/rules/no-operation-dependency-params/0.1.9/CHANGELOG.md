## 0.1.9

Exempt inherent consuming type-state builder methods (owned by-value `self` with an explicit return type; never `&self`, `&mut self`, typed receivers, void operations, or trait `impl` methods) inside factory wiring files (`factory.rs` / `**/factory.rs`) so zero-`dyn` static composition builders in edge factories work cleanly.

## 0.1.8

Remove name-based `dependencies` and `dependency-names` parameters, `{*Scratch,*WorkerState}` / `{scratch,*_scratch,worker_state,*_worker_state}` suffix and parameter globs, and the hardcoded `Instruments` leaf shortcut. Retain only layout configuration (`wiring`, `provider-root`, `entry-root`).

Detect dependencies, behavior contracts, mutable interior-mutability state (`Mutex`, `RwLock`, `RefCell`, `Cell`, `UnsafeCell`, `SyncUnsafeCell`, `Condvar` passed directly or inside transparent containers), and reusable local worker state structurally: catch any non-standard external trait bound, any workspace behavior trait with receiver methods or non-standard supertraits, any concrete implementer (including `impl Trait for &mut T`) or non-value cross-file component record, any record transitively storing collaborator or behavior fields (resolving workspace package imports and associated-type bounds across crates), trait-returned associated state (`Self::Assoc` returned by one method and passed back as `&mut Self::Assoc` in another trait, subtrait, or `impl` method), and non-value, non-passthrough mutable container records owned in the same crate on an active worker or service (without leaking single-parameter passthrough wrappers, `AsRef`-exported products, `Copy`/value-derived types, fieldless enums, lifetime-parameterized immutable borrowed views, lazy write-once memoization such as `OnceLock`/`OnceCell`/`LazyCell`/`LazyLock`, or atomics; nested interior-mutability fields inside records remain checked by `no-dependencies-in-data`). Exclude `Hash::hash`/`hash_slice` accumulators, standard Serde `Deserialize`/`Deserializer`/`Serialize` protocols, mandatory `#[cfg(test)]` items and `#[cfg(test)] mod` files, and test/bench/fixture code.

## 0.1.7

Recognize a reader constructed from an unbound worker and a shared slice. Require a direct borrow of the chosen field and the supplied slice. Keep reporting substitutions and operations on an already bound reader.

Allow an observer and slice to be borrowed from a worker that retains a caller-selected policy. Verify its generic associated type and reject a family implemented by the reader itself, a blanket implementation, or an unresolved alias.

## 0.1.6

Identify local interfaces by receiver methods in interface.rs, including shared loans through aliases and generic bounds. Follow directly retained state records when parameters use a different label. Exclude unrelated imports and shadowing generic parameters.

## 0.1.5

Treat a standard Hash implementation’s Hasher parameter as a per-call accumulator. Keep other generic collaborators on their constructed owner.

## 0.1.4

Recognize a direct conversion from a shared worker and exclusive scratch to a
reader borrowing both under the same generic type. Check the change of type
arguments, the selected worker field and the retained buffer. Continue checking
operations on the reader independently. Treat a request carrying an explicit
`Self` as an existing owner, including in a receiverless fork.

## 0.1.3

Bind reusable scratch and worker state at construction. Keep per-call inputs and outputs on operations.

## 0.1.2

Expose construction through src/factory.rs and keep implementation choices at the edge.

# no-operation-dependency-params

## 0.1.1

Exclude mandatory test guards and their descendants before resolving operation inputs, imports and owner implementations. Keep mixed alternatives and negated test guards eligible.

Follow behavior in conversion bounds, associated arguments and unknown containers. Resolve passive item records and distinguish imported data from namesake traits and aliases. Keep mutable marker bounds eligible.

Check methods in wiring files while allowing free composition functions and constructors. Recognize inherited behavior, dynamic contracts and mutable or boxed generic implementations even without role suffixes.

Check function pointers, callable bounds and mutable borrows of opaque or dynamic trait implementations as per-call behavior. Follow aliases, supertraits (including where Self bounds) and associated types across files in a source root. Inspect standard collections while keeping nominal data buffers eligible.

Treat receiverless methods that take an existing owner as operations. Exclude test-only items guarded by compound cfg predicates.

## 0.1.0

Check configured dependency parameters on trait declarations, implementations and module helpers.
