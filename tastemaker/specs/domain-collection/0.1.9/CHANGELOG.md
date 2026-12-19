## 0.1.9

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.1.8

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.1.7

Render the implementation prompt when scaffolding a selected member. Keep the constructor declaration visible to the checker.

## 0.1.6

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.1.5

Restrict grouped proofs to directory modules with test.rs and optional fixtures.rs. Require each module to contain declarations only.

Generate and check component wiring for each discovered instance.

## 0.1.4

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.1.3

Leave the operation shape to its owner. Check passive collection data and distinguish optional collection modules from concept modules.

## 0.1.2

Link nested member modules and check unfinished inputs, empty contracts and vacuous tests.

## 0.1.1

Generate the collection contract and its implementations.

# 0.1.0

- Introduce `idiomatic.arch/domain-collection@0.1.0` for declared domain collections (`collections/<name>/`) whose entries may hold `item.rs`, `types.rs`, `item_test.rs`, and grouped `item_test/` helpers while keeping regular domain concepts strictly closed.
