## 0.2.15

- Adopt `<Verb>Client` naming for public SDK entry contracts (replacing `<Verb>EntryServicePort`) across templates, `component-factory-shape`, `edge-composition@0.1.2`, and `edge-service-port@0.1.1`.
- Add `entry-interface` rule requiring one `<Verb>Client` trait plus optional returned consumer handle traits, while forbidding `*Port`/`*UseCase` hex jargon and unreturned auxiliary/callback traits.

## 0.2.14

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.2.13

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.2.12

Require a single build that forwards all supplied inputs directly to the entry factory. Exercise that build in substitution tests.

## 0.2.11

Require each edge operation to implement its own service port. Keep the public factory as the only route to constructing the operation.

## 0.2.10

Generate the public error enum and its required error derive from one declaration. Keep failure variants and messages as author inputs.

## 0.2.9

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.2.8

Close each operation directory over its declared roles. Keep named constants in constants.rs and test data in the test-only fixtures.rs. Reject arbitrary sibling modules and nested fixture trees.

Require a baseline and a replacement case that exercise the real composition path. Name the private implementation after its service contract.

## 0.2.7

Require composition tests and discover connection tests when the operation opens clients.

## 0.2.6

Bind the supplied workflow once and expose each SDK entry through the resource contract.

## 0.2.5

Wire each discovered edge operation through its own factory and typed contract.

## 0.2.4

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.2.3

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.2.2

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.2.1

Route SDK requests through composed inbound contracts.

# entry 0.2.0

- Support composed SDK handle entries (`Linter`, `Runner`, `Validator`) and nominal handle selectors (`cache::*`, `report::*`) alongside classic verb functions.
- Place optional `entry-helper` modules (`constants.rs`, `pool.rs`, `corpus.rs`, `headings.rs`, `openers.rs`, excluding `interface.rs`), use `entry-types` for `types.rs`, allow optional `connections.rs` (`min = 0, max = 1`), and permit `instrumentation::*` / `crate::domain::*` imports in `entry.rs`.

# entry 0.1.3

Test support stays inside the crate under test.
