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
