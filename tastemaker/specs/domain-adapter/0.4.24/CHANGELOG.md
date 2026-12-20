# domain-adapter 0.4.24

- Pin `io-at-boundary` to `0.4.0` to keep in-memory domain adapters independent of host clocks.

## 0.4.23

- Bump `crate-factory` to `0.1.8` and `contract-type-ownership` to `0.1.3`.

## 0.4.22

- Update pinned child rules and specs to structural, project-agnostic definitions.

## 0.4.21

Use the updated executable role check for collection items.

## 0.4.20

Require removal of temporary guidance about factory visibility from service owner modules.

## 0.4.19

Use production method coverage checks that distinguish unit-only declarations from shipping behavior.

## 0.4.18

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.4.17

Admit the same root-level shared case proof as the domain layout. Reject helper variants and nested copies.

## 0.4.16

Refresh pins for the CLI runner boundary. Other crate roles retain their current contracts.

## 0.4.15

Render the implementation prompt when scaffolding a selected member. Keep the constructor declaration visible to the checker.

## 0.4.14

Check the service port beside each application service, domain concept service, nested service or reader discovered by these placements. Preserve passive contracts without a service.

## 0.4.13

Reject empty data modules in a concept or private sub-concept. Verify discovery through the enclosing workflow.

## 0.4.12

Require the generated application checker in the completed test file. Keep the independent workflow check that the test exercises the contract.

## 0.4.11

Generate and check the component-private service, constructor and port implementation for each concept, including nested services.

## 0.4.10

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.4.9

Use the service test scaffold that shows how to verify commands returning unit.

## 0.4.8

Share private service roles while distinguishing locally owned contracts from contracts implemented by adapters.

## 0.4.7

Generate nested role modules and require a contract and local factory for every service.

## 0.4.6

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.4.5

Expose construction through src/factory.rs and keep implementation choices at the edge.

## 0.4.4

Use the updated contracts for independently scaffolded roles. Discover collections under each concept and check member implementations and proofs.

## 0.4.3

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker. Discover collections under each concept and check member implementations and proofs.

## 0.4.2

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker. Discover collections under each concept and check member implementations and proofs.

## 0.4.1

Enforce module visibility and reject forwarded implementation names in every instance, including standalone use.

## 0.4.0

Expose the concept's contract modules and keep its service crate-visible. Check public types and
errors for implementation details. Allow a crate-level composition module to construct services.

## 0.3.4

Own the flat concept module locally. A new module declares only its own placed interface and service.

## 0.3.3

Use the service and collection scaffolds of concept 0.3.4.

## 0.3.2

Clarify dependency inversion (DIP), constructor injection (DI) and composition root ownership.

## 0.3.1

- Replace RyoQL `in [...]` with `glob_any` and pin tm 0.1.4-compatible child versions.

# domain-adapter 0.3.0

- Remove Cargo.toml dependency-mirroring parameters (`normal-packages`, `dev-packages`, `internal-packages`) and redundant `internal-package-allowlist`; dependency direction and adapter isolation remain enforced by workspace `layer-order` and `no-adapter-dependencies@0.1.0`.
- Pin `idiomatic.arch/concept@0.3.3`.

# domain-adapter 0.2.1

Pin `no-adapter-dependencies@0.1.0`, `replay-covers-interface-methods@0.1.0`, `types-shape@0.1.0`, `schema-shape@0.1.0`, `no-process-globals@0.2.0`.
