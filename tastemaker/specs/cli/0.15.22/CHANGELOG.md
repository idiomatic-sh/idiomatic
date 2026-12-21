## 0.15.22

Use `command@0.3.15` for bracketed refusal directives.

# cli 0.15.21

- Bump `crate-factory` to `0.1.8`.

## 0.15.20

Align `src/output/render/factory.rs` template alias from `render-factory` to `additional-component-construction` so `crate-factory`'s `single-factory` check recognizes the placed render factory cleanly.

## 0.15.19

Generalize `entry-dispatch` so runner structs, helper dispatch methods, and recorder fields are recognized structurally without hardcoding `CliRunner`, `CliRunnerService`, or `kit`, and enforce a single runner struct implementing both `run` and `run_captured` per `resources/service.rs` (rejecting split runners and competing decoy runners while allowing unrelated helper structs).

## 0.15.18

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.15.17

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.15.16

Keep generated bindings and contract checks aligned with the Rust module import rules.

## 0.15.15

Use crate-visible command contracts throughout the command tree. Reject public runner signatures exposing command roles, parsed arguments or internal outcomes.

## 0.15.14

Use the command contract with a single production build per operation.

## 0.15.13

Scaffold a private instrumented runner and a public runner contract for CLIs with render adapters.

## 0.15.12

Require each edge operation to implement its own service port. Keep the public factory as the only route to constructing the operation.

## 0.15.11

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.15.10

Remove the unrestricted tests/replay file placement. Product replay specs own their test files.

Require resources and command declarations to have a matching directory.

Close the renderer directory over the presentation roles. Each declared format requires its own implementation and its own test.

Require a baseline and a replacement case that exercise the real composition path. Compose only the selected command in the crate factory and keep serialization statically dispatched.

## 0.15.9

Require composition tests and discover connection tests when the operation opens clients.

## 0.15.8

Carry each selected workflow through startup and publish only the command or resource boundary.

## 0.15.7

Wire each discovered edge operation through its own factory and typed contract.

## 0.15.6

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.15.5

Expose construction through src/factory.rs and keep implementation choices at the edge.

## 0.15.4

Check binary startup, resource dispatch and edge forwarding. Include timing observers in first-render checks.

## 0.15.3

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker. Determine the output layout from its own files without matching any package name.

## 0.15.2

Use the command composition scaffold.

## 0.15.1

- Pin tm 0.1.4-compatible child spec and rule versions.

# cli 0.15.0

- Pin `idiomatic.arch/command@0.3.0`.
- Place optional hexagonal presentation render modules at `src/output/render.rs` and `src/output/render/{*file}`, and allow `src/resources.rs` to invoke `crate::output::render::factory`.
- Update `commands`, `edge`, `outcome`, `outcome-remedy`, `output`, `output-pager`, `output-progress`, `resource`, and `command-module` templates so injected v2 CLIs (with `pub(crate)` internal modules, `Edge<I>`, `CliRunner`, `QueryDispatcher`, and injected `ProgressSlot` with zero process-global statics) validate cleanly.

# cli 0.14.2

Test support stays inside the crate under test.
