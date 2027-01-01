# sdk 0.3.23

- Add optional `vocabulary-resource` template (`src/resources/{module}.rs`, excluding directory-backed `resource` files) for pure curated vocabulary/builder SDK submodules with no verb directory, enforced by `resource-declarations`, `reexport-boundary`, `crate-public-surface`, and `unfilled-scaffold`.
- Bump `entry` to `0.2.15` (adopting `Client` / `<Verb>Client` public SDK contracts plus returned consumer handle traits and forbidding `*Port`/`*UseCase` hex jargon or unreturned callback traits in SDK `interface.rs`).
- Update `verb-resolves`, `reexport-boundary`, and `resource` template to `Client` / `<Verb>Client` + returned consumer handles (forbidding external `*::interface::*`, external `*::schema::*`, `*Spec` items, and hex `*Port`/`*UseCase` re-exports while preserving passive `{types,errors}` and single-segment crate-root re-exports).
- Wire `idiomatic.arch/no-stuttering-names@0.1.0` on `src/**/*.rs` (excluding tests/fixtures/cases) forbidding redundant crate/module prefixes on public SDK declarations.
- Wire `idiomatic.arch/types-shape@0.1.1` on `src/**/types.rs` (excluding `**/*_test.rs`) so SDK `types.rs` files stay passive data and standard trait impls only.

# sdk 0.3.22

- Bump `crate-factory` to `0.1.8` and `contract-type-ownership` to `0.1.3`.

## 0.3.21

- Bump `contract-type-ownership` to `0.1.2` so SDK resource modules may expose the SDK's own shared `crate::domain::<concept>::{types,errors}` edge vocabulary.

## 0.3.20

- Update pinned child rules and specs to structural, project-agnostic definitions.

## 0.3.19

Apply the contract-aware crate surface. Only a designated contract can forward named vocabulary.

## 0.3.18

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.3.17

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.3.16

Use the same build in production and substitution tests for each operation.

## 0.3.15

Refresh pins for the CLI runner boundary. Other crate roles retain their current contracts.

## 0.3.14

Require each edge operation to implement its own service port. Keep the public factory as the only route to constructing the operation.

## 0.3.13

Generate the public error enum and its required error derive from one declaration. Keep failure variants and messages as author inputs.

## 0.3.12

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.3.11

Require matching resource and operation directories. Their module files declare children and exports, while macro files hold macro_rules declarations.

Require a matching directory for SDK domain concepts. Their module files contain declarations only.

Require a baseline and a replacement case that exercise the real composition path. Use the service implementation name in the entry fixtures.

## 0.3.10

Require composition tests and discover connection tests when the operation opens clients.

## 0.3.9

Bind the supplied workflow once and expose each SDK entry through the resource contract.

## 0.3.8

Wire each discovered edge operation through its own factory and typed contract.

## 0.3.7

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.3.6

Expose construction through src/factory.rs and keep implementation choices at the edge.

## 0.3.5

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.3.4

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

# sdk 0.3.3

Check the public surface and signature vocabulary on every instance.

## 0.3.2

Use the SDK entry composition scaffold.

## 0.3.1

- Replace RyoQL `in [...]` in reexport-boundary and pin tm 0.1.4-compatible child versions.

# sdk 0.3.0

- Remove the `reexports` parameter and `list-matches-source` mirror rule so products no longer mirror SDK `pub use` lines in `tastemaker.toml`.
- Add the structural `reexport-boundary` rule verifying that SDK resource and sub-resource modules only `pub use` public crate-root items (`crate::Item`), public `types`/`errors`/`interface` items, or local verb `entry`/`connections` items — never `adapters`, `use_case`, `fixtures`, `service`, `composition`, `schemas`, `factory`, `concepts`, or wildcard globs.

# sdk 0.2.0

- Pin `idiomatic.arch/entry@0.2.0`.
- Accept composed handle exports (`<resource>::<Handle>`), public sub-resource modules (`<resource>::<subresource>::*`), and `pub(crate) mod` internal entry modules in `resource`, `entry-module`, and `verb-resolves`.

# sdk 0.1.5

SDK tests own their test support. The SDK resources declare their reexports and place entry 0.1.3.
