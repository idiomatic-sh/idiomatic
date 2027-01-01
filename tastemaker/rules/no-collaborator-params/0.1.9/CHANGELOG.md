# no-collaborator-params

## 0.1.9

Exclude public SDK consumer contracts in `src/public/*/client.rs` from facade-trait harvesting alongside `interface.rs`, and exclude direct parameter types whose resolved qualified path starts with a third-party non-workspace crate (not `crate`/`self`/`super`, not a workspace package/lib/dependency root, and not a local module) from colliding by bare leaf name with workspace-defined traits.

## 0.1.8

Distinguish a resolved local data enum from a same-named foreign collaborator. Keep gated, unresolved and collaborator-bearing arguments subject to the injection check.

## 0.1.7

Reserve constructor injection for receiverless functions. Check consuming and typed receivers even when they return their own type or a wrapper containing the collaborator.

Follow a returned trait object alias through its associated type bindings. A parameter used only for resolved bindings exposes a collaborator when an accessor or callback exposes a bound slot. Keep reporting unresolved uses, mixed uses with an exposed slot, and independent accessors.

## 0.1.6

Resolve bare and `self::` parameter types against data structs in the same Rust module as the function, trait or implementation. A collaborator trait in another crate can share the name. Require an unconditional declaration as evidence. Conditional derives preserve the declaration. Treat imported names, conditional declarations, block-local functions, enums and aliases conservatively. Keep explicit trait paths, bounds, collaborator-holding structs and unresolved names subject to the check.

Follow qualified associated types returned directly or exposed to callbacks, matching both the trait and the associated type. The spec includes composition and factory files as evidence while leaving root functions free to wire dependencies.

Read Cargo manifests alongside Rust sources to resolve worker types by their library name, explicit dependency alias or public library reexport. Follow public fields, accessor returns and forwarded associated types together, including inherited slots and implementation aliases. Distinguish references to `Self` from another type’s projections, and check `where Self` supertraits. A known generic trait that uses a slot solely for incoming data can constrain a helper without providing that type to it.

Check how a helper uses each generic bound in its parameter types, generic declarations and where clauses. Unknown wrappers in stored fields and accessor results no longer imply private storage. A type argument used only in a worker payload or an associated type equality can describe call data. Match argument positions to stored fields, including enum variants and aliases. Keep diagnostics for directly supplied collaborators, accessible wrappers, mixed uses and unknown holders. Check production methods on storage structs in their own package and production trait declarations for access to a generic field or an associated type. Check the visibility of the selected field and resolve holders and supertraits by package. Follow associated type definitions, inherited accessors, callback arguments (including generic and where bounds) and public slots on returned bundles. Ignore accessors in test files, benchmarks, fixtures and blocks guarded by `#[cfg(test)]`. Keep enum and alias storage analysis separate from service discovery.

## 0.1.5

Check operations declared on traits and defined in trait implementations. Match direct parameter types against both method and inherited bounds. Ignore bounds used only inside nominal data arguments on these operations. Keep constructors and per-call worker data eligible under the same rules as inherent methods.

## 0.1.4

Check the module and package of local data structs before matching direct parameters by trait name. Keep trait objects, bounds, collaborator structs and unresolved paths subject to the existing checks.

## 0.1.3

Precision fixes for `*Env` associated-type qualification and service-struct field storage resolution:
- Qualify `stored-env-assocs` by `(env_trait, assoc_name)` instead of bare `assoc_name`, requiring `E::Assoc` fields to match an `*Env` bound on `E` and `<SelfTy as Trait>::Assoc` type-anchor fields to name an `*Env` trait after `as`. This prevents non-`*Env` associated-type anchors (such as `<E::Scan as ScanWorkers>::Project`) from falsely tainting unstored `*Env` associated types with the same name (`ScanEnv::Project: ProjectTables`), and likewise qualifies `param-stored-assoc` by `env_trait`.
- Resolve `stored-prod-tps` on production structs structurally through transparent wrappers (`&T`/`&mut T`, parentheses, tuples, slices, arrays, raw pointers, `for<'a>`, `Option`, `Box`, `Arc`, `Rc`, `Vec`, `Cell`, `RefCell`, `OnceCell`, `Mutex`, `RwLock`) plus transitive same-package nominal wrapper structs (`file-package` match), rather than walking all arbitrary field descendants. This prevents helper transfer structs in `service.rs` wrapping external/cross-package storage containers (`FileBuffers<S>`, `BTreeMap<K, GroupWorkerState<S>>`, `S::Table`) from falsely tainting per-call storage handle traits (`Tables`), while still catching collaborator fields stored directly, inside transparent wrappers, or transitively inside same-package `*Ports`/`*Parts`/context wrapper structs (even across `types.rs` with renamed generics), and without weakening function-bound checks against borrow-bundle smuggling.

## 0.1.2

- Exclude crate-root composition entry points (`src/lib.rs`, `src/main.rs`) from checked functions alongside `factory.rs` and `composition.rs`, so crate-root adapter-graph constructors (`linked`, `register`, `compose`) taking capability traits like `Instruments` pass while still allowing struct collaborator discovery in crate roots.

## 0.1.1

Precision fixes for multi-crate workspaces, `*Env` data traits, method `where` clauses, and structural parameter types:
- Scope facade-trait inference to traits defined in the same package (`file-package`) as the collaborator-holding struct's `impl`, so cross-package adapter implementations of upstream data/storage traits (e.g. an adapter crate implementing `Tables`) do not pollute `collaborators` workspace-wide while same-package facade traits remain caught.
- Only include an `*Env` associated type's trait bounds in `env-bound-names` when that associated type actually appears in a non-`PhantomData` field of a production struct (e.g. `E::Instruments` or `<E as Env>::Instruments`), allowing unstored per-call data associated types (such as `type Host: HostTables`) as parameters.
- Restrict `where`-clause checking on candidate functions to predicates constraining a type parameter declared in the function's own `<...>` or appearing as a direct parameter type, so `&self` methods constraining `self`'s own enclosing `impl` type parameter (e.g. `where R: Run<S>`) pass while drilled bounds remain caught.
- Inspect parameter types structurally through transparent wrappers (`&T`/`&mut T`, parentheses, tuples, slices, arrays, raw pointers, `for<'a>`, `impl Trait`, `dyn Trait`, `Option`, `Box`, `Arc`, `Rc`) instead of walking all arbitrary descendants of `param-list`, preventing false positives on nominal generic scratch/request arguments (e.g. `&mut Scratch<E::Store, L, I>`) and `<T as Trait>::Assoc` qualified-path projections while still catching direct `&I`, `Option<&I>`, `Arc<I>`, `&E::Instruments`, `&impl Trait`, and `&dyn Trait` parameters.

## 0.1.0

New. Structurally derives the injected collaborator trait set from the codebase itself — the union of every `*Env` trait, every outer trait bound on an associated type of any `*Env` trait, every outer trait bound (`type-bound -> path-type -> path`, excluding nested generic arguments like `S` in `K: Kernels<S>`) on a generic type parameter stored as a non-`PhantomData` field of a service struct (in `**/service.rs` or `**/use_case.rs`), and every non-standard facade/mirror trait implemented by any collaborator-holding struct across `src/**/*.rs` (including borrow-bundle structs in `types.rs`) — while keeping standalone per-call data/storage handle traits (and `PhantomData`-only type parameters) allowed as parameters. Flags any non-constructor function whose parameter types, generic bounds, `where` clause, or enclosing inherent `impl` generic bounds reference an injected collaborator trait, as well as any `self`-capturing closure passed directly to a free-function `call-expr` inside a collaborator-holding struct's method. Constructors and builders are detected purely structurally by return type (`Self`, `Result<Self, _>`, `Option<Self>`, or the enclosing inherent `impl`'s own nominal type and its `Result`/`Option` wrappers) — never when taking `&self`/`&mut self`, never by function name prefix, and never via a blanket `impl Trait` return exemption — plus generic constructor/combinator functions (no `&self`/`&mut self`) that take a collaborator type parameter `X` by value (not `&X`/`&mut X`) and return a nominal wrapper type mentioning `X` as a type argument (e.g. `Swapped<Self, X>`). Trait declarations, trait implementations (`impl Trait for Type`), factories, compositions, tests, benches, and fixtures are excluded.
