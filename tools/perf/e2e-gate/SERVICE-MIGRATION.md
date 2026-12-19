# Ryo service migration findings

## Dependency inversion scan

Applying the #778 TM assets at `fd4f56a79` to the unchanged #761 crates retained every original fingerprint. The new scan found **5,625 findings across 680 files**. Multiple rules can report the same operation.

| Check | Additional findings | What changed |
|---|---:|---|
| `no-collaborator-params` | 255 | Check stored collaborators passed to trait methods and their implementations. Exclude bounds used only inside ordinary data. |
| `role-construction-at-root` | 212 | Match concrete implementations in consumer fields, parameter types, aliases, defaults, results and construction sites. |
| `constructor-uses-inputs` | 0 | Check for discarded inputs regardless of name. A read alone cannot prove the correct child receives the value. |

The initial rules at `c8c8cd55b` reported 5,620 findings. Recognizing receiverless constructors that return `Self` added five scheduler selections in the SDK’s `pool.rs`. These need review against the edge’s assembly responsibilities. The stack including #776 returned **5,623** findings. The only two differences from the frozen scan are the Quiet and Markdown renderer fixes.

In temporary fixtures at each of the 461 service paths, the four original controls and the new `constructor-uses-inputs` check each reported one finding. The fifth control adds an inherent constructor with a named, unused generic argument. These checks produced 2,305 findings with no missing or duplicate paths per rule.

The new cases use unrelated names for contracts and implementations. The rules work from written Rust syntax, role placements and trait bounds. Names shared by unrelated types can collide. Macro expansion, substitution and the identity of the selected implementation still require compiled and runtime checks.

To repeat the comparison, use a disposable checkout of `d97f3ed5d`. Restore only `tastemaker/`, `projects/ryo/tastemaker/` and `projects/ryo/tastemaker.lock` from `fd4f56a79`. Verify `git diff --exit-code 95f05bd6a -- projects/ryo/crates`, then run `tm --root projects/ryo validate` and `tm --root projects/ryo --json check`. Compare the multiset of rule, path and fingerprint with the original scan.

## Original scan before migration

Ryo source frozen at [#761](https://github.com/idiomatic-sh/idiomatic/pull/761), commit `95f05bd6a`. The same 24 crates were checked with the #761 rules and with the new specs at [#773](https://github.com/idiomatic-sh/idiomatic/pull/773), commit `1800c2e89`. The repository-only replay runner change at `e08097a9f` left the Ryo configuration and source unchanged. The counts are individual findings. Multiple checks can flag the same source file.

| Rule | Column | Obligation | Existing | Additional | Total | Files |
|---|---|---|---:|---:|---:|---:|
| `idiomatic.arch/no-ignored-port-params` | Ignored | Existing port parameters ignored by implementations | 64 | 0 | 64 | 19 |
| `idiomatic.arch/no-unwrap-or-default` | Fallback | Existing failure paths that silently supply defaults | 9 | 0 | 9 | 9 |
| `idiomatic.arch/no-concrete-collaborator-in-core` | Default | Reject configured concrete collaborators in generic defaults | 0 | 3 | 3 | 3 |
| `idiomatic.arch/concrete-service-implementation` | Service | Require a concrete service and a production behavior trait implementation on each service | 0 | 260 | 260 | 258 |
| `idiomatic.arch/service-operations-on-traits` | Bypass | Expose behavior through trait implementations on services, adapters, use cases and executable items | 0 | 1991 | 1991 | 321 |
| `idiomatic.ryo/service-takes-instruments` | — | Retain earlier constructor checks on their existing placements | 0 | 0 | 0 | 0 |
| `idiomatic.arch/component-replay` | — | Preserve discovery of independently replayable production roles | 0 | 0 | 0 | 0 |
| `idiomatic.ryo/instruments-composed-at-edge` | — | Keep instrument selection at process entry points | 0 | 0 | 0 | 0 |
| `idiomatic.arch/no-collaborator-params` | — | Keep existing collaborator parameter checks in force | 0 | 0 | 0 | 0 |
| `idiomatic.arch/no-operation-dependency-params` | Parameters | Reject configured dependency arguments in trait methods, implementations and ordinary helpers | 0 | 215 | 215 | 190 |
| `idiomatic.arch/component-construction-at-root` | Selection | Detect concrete service, adapter and use-case selection outside edge or factory assembly | 0 | 2428 | 2428 | 239 |
| `idiomatic.arch/executable-implements-role` | — | Require the role trait for each executable item, adapter and use case | 0 | 0 | 0 | 0 |
| `idiomatic.ryo/service-constructor-kit` | Constructor | Require an inherent constructor with a typed instrumentation kit for each declared service | 0 | 188 | 188 | 188 |
| `idiomatic.arch/composition-wiring` | — | Retain the build and composition contract for edge wiring | 0 | 0 | 0 | 0 |

The scan retained all 73 existing findings and added 5,085. It reported 5,158 findings in 657 files.

## Counts by crate spec

Each row groups findings by the spec assigned to the crate. Workspace checks also contribute to these totals.

| Crate spec | Crates | Existing | Added | Total |
|---|---:|---:|---:|---:|
| `cli-crate` | 1 | 1 | 3 | 4 |
| `domain-adapter-crate` | 3 | 37 | 786 | 823 |
| `domain-crate` | 8 | 17 | 1178 | 1195 |
| `language-crate` | 9 | 10 | 2914 | 2924 |
| `sdk-crate` | 1 | 0 | 0 | 0 |
| `workflow-crate` | 2 | 8 | 204 | 212 |

## Counts by crate

The table omits checks that reported zero findings across all crates. The column names match the rule table above.

| Crate | Bypass | Ignored | Selection | Service | Constructor | Fallback | Default | Parameters | Total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `edges/cli` | 1 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 4 |
| `edges/sdk` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `engine` | 345 | 20 | 25 | 35 | 3 | 0 | 0 | 0 | 428 |
| `kernel/operators` | 511 | 11 | 1 | 51 | 0 | 4 | 0 | 0 | 578 |
| `kernel/plan` | 221 | 0 | 0 | 41 | 1 | 0 | 0 | 0 | 263 |
| `kernel/programs` | 64 | 2 | 1 | 6 | 0 | 0 | 0 | 0 | 73 |
| `kernel/relations` | 12 | 0 | 6 | 4 | 4 | 0 | 0 | 0 | 26 |
| `kernel/ryoql` | 144 | 0 | 0 | 15 | 0 | 0 | 0 | 0 | 159 |
| `kernel/symbols` | 35 | 0 | 0 | 3 | 0 | 0 | 1 | 0 | 39 |
| `kernel/table/adapters/store` | 120 | 0 | 14 | 15 | 8 | 0 | 0 | 0 | 157 |
| `kernel/table/interface` | 23 | 0 | 0 | 3 | 0 | 0 | 0 | 0 | 26 |
| `kernel/tree` | 25 | 0 | 0 | 4 | 0 | 0 | 2 | 0 | 31 |
| `languages/adapters/css` | 25 | 0 | 48 | 5 | 3 | 0 | 0 | 5 | 86 |
| `languages/adapters/go` | 21 | 0 | 330 | 2 | 24 | 0 | 0 | 32 | 409 |
| `languages/adapters/html` | 8 | 0 | 66 | 3 | 4 | 0 | 0 | 5 | 86 |
| `languages/adapters/json` | 4 | 0 | 40 | 2 | 4 | 0 | 0 | 3 | 53 |
| `languages/adapters/markdown` | 4 | 0 | 59 | 2 | 6 | 0 | 0 | 3 | 74 |
| `languages/adapters/python` | 36 | 10 | 902 | 14 | 53 | 0 | 0 | 83 | 1098 |
| `languages/adapters/rust` | 35 | 0 | 407 | 4 | 32 | 0 | 0 | 42 | 520 |
| `languages/adapters/toml` | 27 | 0 | 67 | 4 | 7 | 0 | 0 | 7 | 112 |
| `languages/adapters/typescript` | 54 | 0 | 374 | 8 | 24 | 0 | 0 | 26 | 486 |
| `languages/interface` | 105 | 14 | 75 | 17 | 15 | 3 | 0 | 9 | 238 |
| `workflows/query` | 166 | 6 | 11 | 21 | 0 | 2 | 0 | 0 | 206 |
| `workflows/validate` | 5 | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 6 |
| **Total** | 1991 | 64 | 2428 | 260 | 188 | 9 | 3 | 215 | 5158 |

## Changes to the specs

- Ryo’s `domain-crate`, `domain-adapter-crate`, `language-crate`, `workflow-crate`, `cli-crate` and `sdk-crate` select `injected-components`. This applies the same obligations to domain concepts, nested readers and application services. Shared domain, concept, adapter and collection specs still enforce their existing file shapes.
- Ryo’s `workspace` supplies role conventions, the entry points, and the dependency names for `idiomatic-rust`. Executable items, use cases and adapters must implement their role. Construction and signature checks continue into provider directories.
- `application-service` and `use-case` now allow injected owners with a service contract independently of fixture layout. `nu-hex` selects these revisions for Ryo workflows.
- `language` accepts the named service and its implementations in the five specialized concepts. Its syntax scaffold takes a recorder and records all four operations. Empty and test-only services still fail the shared checks.

## Reading the baseline

The migration targets dependency inversion (DIP) and dependency injection (DI). Callers depend on behavior contracts. The CLI or SDK composition root chooses, configures and injects replaceable implementations. The checks below describe the historical scan. A zero in this inventory does not prove consumers can swap every collaborator through the root.

## What the checks establish

- The six crate specs share `injected-components`. It discovers service modules at every nesting depth. Each crate family has a scenario that fails on an exposed function in a new nested module.
- The workspace checks executable collections, ports and use cases by role. It verifies written implementations and recognized generator patterns. A declaration-only item still has to satisfy its data-only spec.
- The shared Rust spec checks configured dependencies on ordinary calls. Ryo names the dependency types, registration locations and entry points. Provider registration can assemble a language with a supplied recorder. Nested factories cannot choose a concrete no-op kit.
- The CLI and SDK choose instruments. Workflow use cases orchestrate injected collaborators. Real recorder identity, binding a specific service trait at each call site and exact expansions of external macros require compile-time and runtime evidence in addition to syntax checks. A structurally valid constructor can still drop its argument. A use case, adapter or item may use its bound worker’s kit. Its role check alone establishes no recorder propagation.

## How to reproduce the inventory

With Tastemaker 0.1.4, run `tm --root projects/ryo validate` and `tm --root projects/ryo --format json check` at `1800c2e89`. The check exits with findings. Group the findings array by rule and crate, retaining repeated paths for distinct operations. The comparison kept every prior fingerprint. Zero findings do not prove coverage by themselves.

In isolated fixtures the independent negative control replaced implementation text in temporary fixtures at each discovered path. The four service checks each caught 461 defects. The role check caught 223 items, 55 adapters and 21 use cases. It left 82 catalog and 27 refinement declarations alone. The six edge handlers are covered by the existing command, entry and composition checks.
