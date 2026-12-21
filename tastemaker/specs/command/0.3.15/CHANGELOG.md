## 0.3.15

Use bracketed Tastemaker directives in the refusal guidance and prove file and inline scope.

## 0.3.14

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.3.13

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.3.12

Require the canonical `pub(crate)` command contract so the dispatcher can call it without exposing internal CLI types.

## 0.3.11

Require one build function forwarding every input to the command factory. Exercise that same function in substitution tests.

## 0.3.10

Require each edge operation to implement its own service port. Keep the public factory as the only route to constructing the operation.

## 0.3.9

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.3.8

Require a baseline and a replacement case that exercise the real composition path. Place the parser arguments on the interface and bind the command service through its factory.

## 0.3.7

Require composition tests and discover connection tests when the operation opens clients.

## 0.3.6

Carry each selected workflow through startup and publish only the command or resource boundary.

## 0.3.5

Wire each discovered edge operation through its own factory and typed contract.

## 0.3.4

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.3.3

Check the argument type visibility and use a fallible connection constructor.

## 0.3.2

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.3.1

Scaffold command wiring at the composition root.

# command 0.3.0

- Support composed v2 CLI commands (`pub(crate) struct <Part>Arguments`, composer structs in `composition.rs`, optional `connections.rs`, and `command_test/frozen/*` snapshots).
- Allow `crate::languages::*`, `crate::outcome::*`, `crate::output::*`, `crate::edge::*`, `instrumentation::*`, and `core::*` in `command.rs` imports.

# command 0.2.2

Test support stays inside the crate under test.
