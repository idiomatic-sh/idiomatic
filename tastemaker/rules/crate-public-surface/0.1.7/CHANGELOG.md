## 0.1.7

Allow public view modules on immediate domain, domain-adapter and contract concepts. Reject forwarded implementations in a view.

## 0.1.6

Replace hardcoded `CliRunner`, `CliRunnerService`, and `CliRunnerServicePort` checks in `role = "cli"` with structural checks admitting public contract traits, functions, enums, and plain structs while rejecting structs with private fields or `impl` blocks in `resources.rs`.

## 0.1.5

Allow named vocabulary imports in contract roots only. Check every member and reject renames, globs and constructors.

## 0.1.4

Let the final caller select domain collaborators and verify direct constructor forwarding.

## 0.1.3

Permit the CLI runner contract in resources and keep the concrete runner private.

## 0.1.2

Enforce one factory per injectable component, static dispatch and caller-selected dependencies.

## 0.1.1

Expose construction through src/factory.rs and keep implementation choices at the edge.
