# domain 0.4.25

- Pin `domain-structure` to `0.1.15` and verify that a service calling `std::time::Instant::now()` is rejected.

## 0.4.24

- Bump `domain-structure` to `0.1.14`.

## 0.4.23

- Update pinned child rules and specs to structural, project-agnostic definitions.

## 0.4.22

Apply the contract-aware crate surface. Only a designated contract can forward named vocabulary.

## 0.4.21

Check marked guidance at the crate boundary, in the service and factory, and in flat and nested owner modules.

## 0.4.20

Use production method coverage checks that distinguish unit-only declarations from shipping behavior.

## 0.4.19

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.4.18

Adopt the shared domain rules for the root unit helper proof.

## 0.4.17

Refresh pins for the CLI runner boundary. Other crate roles retain their current contracts.

## 0.4.16

Render the implementation prompt when scaffolding a selected member. Keep the constructor declaration visible to the checker.

## 0.4.15

Check the service port beside each application service, domain concept service, nested service or reader discovered by these placements. Preserve passive contracts without a service.

## 0.4.14

Reject empty data modules in a concept or private sub-concept. Verify discovery through the enclosing workflow.

## 0.4.13

Require the generated application checker in the completed test file. Keep the independent workflow check that the test exercises the contract.

## 0.4.12

Generate and check the component-private service, constructor and port implementation for each concept, including nested services.

## 0.4.11

Check the generated component constructors across services and collection entries.

## 0.4.10

Share concept and service checks through domain-structure. Keep automatic member construction and proof checks for all standalone domain collections.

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

Use the updated contracts for independently scaffolded roles.

## 0.4.3

Discover nested collections by directory. Allow dependency constructors on item structs while keeping their operations on traits.

## 0.4.2

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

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

# domain 0.3.0

- Eliminate all 9 AST/Cargo.toml mirroring parameters (`composed-services`, `services`, `trait-services`, `declarations`, `data-children`, `collections`, `normal-packages`, `dev-packages`, `internal-packages`), leaving only `adapter-packages`.
- Make `domain-operations` structurally enforce passive data, interface-confined traits (with associated-type-only `*Env` traits in `service.rs`), private service fields, `new`/`with` constructor DI, and prohibition of concrete `*Service` fields or uninjected `*Service::new`/`*Service::with` calls.
- Make `transparent-types`, `role-filenames`, and `collection-entry` structurally infer sibling `schema.rs` enum-generating macros and `src/<concept>/collections/<collection>/<entry>/` collections.
- Rely on workspace `layer-order` and `no-adapter-dependencies@0.1.0` instead of per-crate `Cargo.toml` dependency mirroring.

# domain 0.2.11

Pin `concept@0.3.3`, `no-adapter-dependencies@0.1.0`, `replay-covers-interface-methods@0.1.0`.
