# idiomatic-rust 0.1.33

- Promote universal Rust/DI rules globally into `idiomatic-rust`: `no-process-globals@0.2.0` (exempting only `#[global_allocator]` in `main.rs`), `no-default-trait-methods@0.1.0`, `no-negated-feature-cfg@0.1.0`, `env-beside-struct@0.1.0`, `static-domain-interfaces@0.2.1` (parameterized by `domain-packages`), `validation-at-edges@0.1.0`, `factory-calls@0.1.0`, `case-expectation@0.1.0`, `composition-wiring@0.1.0`, `hollow-services@0.1.0`, `error-shape`, `thiserror-in-errors`, `schema-shape@0.1.0`, `schema-name@0.1.0`, `schema-visibility@0.1.0`, `types-shape@0.1.0` (core/domain/adapter `types.rs`), `must-use-reason@0.1.0`, `nonblank-ignore-reason@0.1.0`, and `fixtures-only-in-tests@0.4.1`.
- Scope `no-concrete-collaborator-in-core` to core/domain/engine/workflow (excluding `**/edges/**`) and allow CLI presentation `dyn` trait objects (`{cli}/src/output/**`, `{cli}/src/edge.rs`, `{cli}/src/resources.rs`, `{cli}/src/resources/**/command.rs`, `{cli}/src/resources/**/schemas.rs`). Keep `no-collaborator-params@0.1.3` strictly enforced everywhere including CLI and SDK edges.

# 0.1.32

- Update `idiomatic.arch/no-collaborator-params` from `0.1.2` to `0.1.3` so `*Env` associated-type field inference qualifies by `(env_trait, assoc_name)` (preventing non-`*Env` anchors like `<E::Scan as ScanWorkers>::Project` from colliding with unstored `*Env` associated types) and service-struct field storage resolves structurally through transparent wrappers and transitive same-package wrapper structs (preventing helper transfer structs wrapping cross-package storage containers like `FileBuffers<S>` from tainting per-call storage handle traits).

# 0.1.31

- Update `idiomatic.arch/one-type-per-name` from `0.2.1` to `0.2.2` recognizing `languages/adapters/{provider}`.

# 0.1.30

- Exclude crate-local test-support harness files (`**/tests/support.rs`, `**/tests/support/**`) from `idiomatic.arch/test-imports@0.1.0` alongside `**/tests/fixtures/**` and `**/tests/ui/**`.

# 0.1.29

- Update `idiomatic.arch/no-collaborator-params` from `0.1.1` to `0.1.2` so crate-root composition entry points (`src/lib.rs`, `src/main.rs`) are excluded alongside `factory.rs` and `composition.rs`.

# 0.1.28

- Update `idiomatic.arch/no-collaborator-params` from `0.1.0` to `0.1.1` to fix four precision issues: scope facade-trait inference to same-package traits (`file-package`), only treat `*Env` associated types that are stored in non-`PhantomData` struct fields as injected collaborators, restrict method `where`-clause checks to the function's own generic parameters or direct parameter types, and inspect parameter types structurally through transparent wrappers instead of arbitrary descendants.

# 0.1.27

- Add `idiomatic.arch/no-automatically-derived@0.1.0` on production Rust source (`**/src/**/*.rs`, excluding tests, benches, fixtures, and acceptance suites) to forbid hand-written `#[automatically_derived]` attributes.
- Update `idiomatic.arch/mirrored-types` from `0.2.0` to `0.2.1` so Form B `*Parts<E>` constructor structs are excluded alongside `*UseCaseImpl` and `*Ports`.

# 0.1.26

- Add `idiomatic.arch/no-collaborator-params@0.1.0` to forbid drilling injected collaborator traits (`*Env` traits, `*Env` associated-type bounds, stored service struct collaborator bounds, and facade traits implemented by collaborator-holding structs) through non-constructor function parameters (including `impl`-inherited generic collaborator parameters and `self`-capturing closures passed to free helper functions), excluding factories, compositions, tests, benches, fixtures, and acceptance suites.
- Add `idiomatic.arch/no-lint-suppressions@0.1.0` (`max-suppressions = 0`) on production Rust source (`**/src/**/*.rs`, excluding tests, benches, fixtures, and acceptance suites) banning `#[allow(..)]`, `#[expect(..)]`, and `#[cfg_attr(..., allow/expect(..))]`; scope `allow-attributes-per-file@0.1.0` (`max-allows = 3`) to test, bench, and fixture files.
- Add `idiomatic.arch/closed-vocabulary-mapping@0.1.0` parameterized by `vocabulary-constructors` and `vocabulary-targets` (pass `[]` to opt out).
- Add `idiomatic.arch/no-concrete-collaborator-in-core@0.1.0` parameterized by `concrete-collaborators` (pass `[]` to opt out), excluding composition roots, connections, factories, `main.rs`, adapters, tests, benches, and fixtures.
- Add `idiomatic.arch/no-dyn-trait@0.1.0` on production Rust source (`**/src/**/*.rs`, excluding tests, benches, fixtures, and acceptance suites).
- Add `idiomatic.arch/no-pointer-identity@0.1.0` on production Rust source (`**/src/**/*.rs`, excluding tests, benches, fixtures, and acceptance suites).

# 0.1.25

Recognize the required Winnow parser stream inputs and the compiled domain-schema owner alongside shared immutable transfers.
