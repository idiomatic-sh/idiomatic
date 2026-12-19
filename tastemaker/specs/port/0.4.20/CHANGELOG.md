# port 0.4.20

- Bump `port-contract-test` to `0.2.1` to reject fake/sibling substitution in adapter contract tests.

## 0.4.19

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.4.18

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.4.17

Keep outbound traits and errors visible within the crate. Generate request and report records at the same visibility.

## 0.4.16

Require each port fake to test its own contract even outside a product workspace.

## 0.4.15

Render the implementation prompt when scaffolding a selected member. Keep the constructor declaration visible to the checker.

## 0.4.14

Generate the public error enum and its required error derive from one declaration. Keep failure variants and messages as author inputs.

## 0.4.13

Check the service port beside each application service, domain concept service, nested service or reader discovered by these placements. Preserve passive contracts without a service.

## 0.4.12

Reject empty data modules in a concept or private sub-concept. Verify discovery through the enclosing workflow.

## 0.4.11

Require the generated application checker in the completed test file. Keep the independent workflow check that the test exercises the contract.

## 0.4.10

Generate and check the component-private service, constructor and port implementation for each concept, including nested services.

## 0.4.9

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.4.8

Use the service test scaffold that shows how to verify commands returning unit.

## 0.4.7

The port fixture directory holds the contract, fake and fake test. Adapter module declarations require a matching implementation directory.

Connect the port module and adapter list to each implementation using the owning port name.

## 0.4.6

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.4.5

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.4.4

Use the updated contracts for independently scaffolded roles.

# port 0.4.3

Require a distinct OutboundPort contract for each outbound adapter. Keep domain services separate from outbound registration.

# port 0.4.2

Clarify dependency inversion (DIP), constructor injection (DI) and composition root ownership.

# port 0.4.1

- Change `templates/fake/template.toml` from `pub struct <Port>Fake` to `pub(crate) struct <Port>Fake`, eliminating `unreachable_pub` suppressions and `contract-fixture-surface` excludes on port fakes inside `#[cfg(test)] pub(crate) mod fixtures`.
- Remove the hardcoded bare `#[must_use]` attribute from `templates/factory/template.toml` and enforce `#[must_use]` / `#[must_use = "..."]` presence on every `pub fn` in `factory.rs` via the new `factory-must-use` rule (`decorates` `target = "must_use"`).

# port 0.4.0

- Plain `#[test]` functions (drops `CASES`/`Word` test-table rules).
- Removes legacy `types/<value>/value.rs` and `tools/<tool>/service.rs` mixed-tier folders.
- Uses `idiomatic.arch/adapter@0.5.0`.
