# nu-hex 0.7.27

Support read-only domain views and their sibling proofs. Enforce environment witness and production struct limits.

## 0.7.26

- Bump `crate-factory` to `0.1.8`, `port` to `0.4.20`, `port-contract-test` to `0.2.1`, and `contract-type-ownership` to `0.1.3`.

# Changelog

## 0.7.25

- Folded `workflow-crate` (`injected-components`, `rust-crate`, `hex-replays`, proof-support templates, `suite-tests`, `crate-public-surface`, `port-layout`, `port-contract-test`, `service-takes-instruments`) and `pipeline`'s two use-case test rules (`test-shape`, `case-expectation`) directly into `idiomatic.arch/nu-hex` and removed `workflow-crate`.

## 0.7.24

Require removal of temporary guidance about factory visibility from service owner modules.

## 0.7.23

Use production method coverage checks that distinguish unit-only declarations from shipping behavior.

## 0.7.22

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.7.21

Keep generated bindings and contract checks aligned with the Rust module import rules.

## 0.7.20

Refresh pins for the CLI runner boundary. Other crate roles retain their current contracts.

## 0.7.19

Declare outbound interfaces, types and errors with crate visibility under the private outbound root. Refer to the inbound data types directly in shared tests. Keep the application namespace and its contracts internal.

## 0.7.18

Require each port fake to test its own contract even outside a product workspace.

## 0.7.17

Render the implementation prompt when scaffolding a selected member. Keep the constructor declaration visible to the checker.

## 0.7.16

Generate the public error enum and its required error derive from one declaration. Keep failure variants and messages as author inputs.

## 0.7.15

Check the service port beside each application service, domain concept service, nested service or reader discovered by these placements. Preserve passive contracts without a service.

## 0.7.14

Reject empty data modules in a concept or private sub-concept. Verify discovery through the enclosing workflow.

## 0.7.13

Require the generated application checker in the completed test file. Keep the independent workflow check that the test exercises the contract.

## 0.7.12

Generate and check the component-private service, constructor and port implementation for each concept, including nested services.

## 0.7.11

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.7.10

Generate and check the same application service type, constructor and port implementation. Keep the operation signature specific to its contract.

## 0.7.9

Use the service test scaffold that shows how to verify commands returning unit.

## 0.7.8

Use cases follow the same directory and declaration rules as application operations.

Require a matching directory for application operations and outbound ports. Their module files contain declarations only.

Keep caller-selected implementations behind the contracts owned by their consumers.

## 0.7.7

Connect the port module and adapter list to each implementation using the owning port name.

## 0.7.6

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.7.5

Expose construction through src/factory.rs and keep implementation choices at the edge.

## 0.7.4

Use the updated contracts for independently scaffolded roles.

## 0.7.3

Use the updated contracts for independently scaffolded roles.

## 0.7.2

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.7.1

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.7.0

Separate the caller contract from its workflow implementation. Check type ownership in public signatures and error fields.

# nu-hex 0.6.4

Require a distinct OutboundPort contract for each outbound adapter. Keep domain services separate from outbound registration.

# nu-hex 0.6.3

Clarify dependency inversion (DIP), constructor injection (DI) and composition root ownership.

# nu-hex 0.6.2

- Select the application and inbound roles that accept injected services.

## 0.6.1

- Replace RyoQL `in [...]` in role-filenames and pin tm 0.1.4-compatible child versions.

# 0.6.0

- Drop dead and allowlist-mirroring parameters (`plugins`, `exposed`, `implements`, `concept-implements`, `item-trait`), retaining only `adapter-packages` and `domain-libraries`.
- Replace allowlisted `plugin-schemas` with structural pairing: any outbound port carrying `schemas.rs` must pair it with `schemas_test.rs` (and vice versa) beside `interface.rs`.
- Upgrade `src/domain/{concept}` to `idiomatic.arch/concept@0.3.3`.

# 0.5.3

- Upgrade `idiomatic.arch/no-process-globals` from `0.1.0` to `0.2.0`.

# 0.5.2

- Upgrade `src/outbound/{port}` from `idiomatic.arch/port@0.4.0` to `idiomatic.arch/port@0.4.1` (`pub(crate) struct <Port>Fake` and factory functions supporting `#[must_use = "..."]` reason strings).

# 0.5.1

- Wire `idiomatic.arch/no-process-globals@0.1.0` on `src/**/*.rs` (excluding tests, fixtures, and acceptance suites).
- Wire `idiomatic.arch/schema-shape@0.1.0` on `src/domain/*/schema.rs` and `src/domain/*/concepts/*/schema.rs`.
- Wire `idiomatic.arch/types-shape@0.1.0` on `src/**/types.rs` (excluding `**/*_test.rs`) to ban inherent `impl` blocks, business-logic trait `impl`s, and free/nested functions in `types.rs`.
- Wire `idiomatic.arch/no-adapter-dependencies@0.1.0` on `Cargo.toml` parameterized by `adapter-packages`.
- Wire `idiomatic.arch/replay-covers-interface-methods@0.1.0` on `["src/**/*.rs", "benches/**/*.rs"]`.

# 0.5.0

- Upgrade `src/domain/{concept}` from `idiomatic.arch/concept@0.2.3` to `idiomatic.arch/concept@0.3.2` + `idiomatic.arch/subconcept@0.1.0` (`src/domain/<concept>/concepts/<subconcept>/`), eliminating legacy `<value>/value.rs` mixed-tier folders and `CASES` boilerplate inside domain concepts.
- Replace `concept-module` with `idiomatic.arch/part-module@0.1.0` checked by `test-group-namespace`.
- Add `role-filenames` over `src/**` directly (`filesystem.file`), unbypassable by manual `[[templates]]`.
