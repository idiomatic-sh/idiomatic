## 0.3.10

Check for temporary scaffold guidance as well as unfilled Rust slots.

## 0.3.9

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.3.8

Keep generated bindings and contract checks aligned with the Rust module import rules.

## 0.3.7

Use the original request, report and error types in shared cases and test subjects. No fixture aliases reexport the use case’s data.

## 0.3.6

Render the implementation prompt when scaffolding a selected member. Keep the constructor declaration visible to the checker.

## 0.3.5

Generate the public error enum and its required error derive from one declaration. Keep failure variants and messages as author inputs.

## 0.3.4

Check the generated factory constructor name and visibility while leaving its typed inputs and return contract to the role.

## 0.3.3

Keep test support in fixtures.rs and the required shared contract in fixtures/contract.rs.

Keep component signatures and generated test modules consistent with their owners.
Identify local contract ownership through explicit direct or grouped imports of `super::interface`. Factory visibility and other sibling modules do not establish ownership.

## 0.3.2

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.3.1

Name required Rust inputs in the scaffold and check unfinished slots with Tastemaker.

## 0.3.0

Scaffold the public request, report and error beside the inbound trait.
Use the declaring crate's contract for an external implementation.

The sample service trims text and rejects blank input. Supply the application
service port and the outbound publication port in their own modules. The use
case maps their requests, results and errors at the boundary. Its tests verify
the published text, absence of publication on refusal and publication failures.

## 0.2.3

Bind collaborators at construction and implement the consumer's inbound contract.

# use-case 0.2.2

Clarify dependency inversion (DIP), constructor injection (DI) and composition root ownership.

# use-case 0.2.1

- Admit an injected service and its environment beside a use case. Keep unowned data and exposed helpers out of service modules.

# use-case 0.2.0

- Plain `#[test]` functions (drops `CASES`/`Word` test-table rules and `src/cases.rs` dependency).
- Static generic DI (`*Env`, `*UseCase`, `*Port`, `Instruments`, and `domain-libraries`) admitted first-class in `use-case-ports`.
- Makes BDD acceptance files optional (`count = { min = 0 }`) so single-use-case cores choose plain tests or Cucumber cleanly.
