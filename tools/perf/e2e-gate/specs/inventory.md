# Ryo architecture inventory

## Visitor contract checkpoint

The [walk handoff](language.md#runtime-requests-and-failures) added nine template findings to the placement baseline below, one per provider. The current total is **14,219** across 24 crates, including 7,607 in language providers. Suppressions remain at 52.

## Closed placement checkpoint

The hosted TM 0.1.6 binary checked the same production sources at [#842](https://github.com/idiomatic-sh/idiomatic/pull/842) and [#845](https://github.com/idiomatic-sh/idiomatic/pull/845). The new rules added 1,263 diagnostics and removed 55. The total rose from 13,002 to **14,210**. A missing constructor can cause a file, declaration and contract finding. Count these as diagnostics rather than independent defects.

The 52 suppressions on both revisions cover 29 uses of trait objects, 16 file lengths, four static domain interface checks, one collaborator parameter, one deeply nested stored type and one validation boundary. The [plan](../PLAN.md#closed-provider-layout--2026-12-14) tracks migration and CI separately.

## Crate inventory

| Crate family | Crate | Findings |
|---|---|---:|
| cli-crate | `crates/edges/cli` | 328 |
| domain-adapter-crate | `crates/engine` | 852 |
| domain-adapter-crate | `crates/kernel/table/adapters/store` | 288 |
| domain-adapter-crate | `crates/languages/interface` | 686 |
| domain-crate | `crates/kernel/operators` | 1,496 |
| domain-crate | `crates/kernel/plan` | 432 |
| domain-crate | `crates/kernel/programs` | 119 |
| domain-crate | `crates/kernel/relations` | 386 |
| domain-crate | `crates/kernel/ryoql` | 223 |
| domain-crate | `crates/kernel/symbols` | 70 |
| domain-crate | `crates/kernel/table/interface` | 112 |
| domain-crate | `crates/kernel/tree` | 81 |
| language-crate | `crates/languages/adapters/css` | 313 |
| language-crate | `crates/languages/adapters/go` | 1,001 |
| language-crate | `crates/languages/adapters/html` | 324 |
| language-crate | `crates/languages/adapters/json` | 265 |
| language-crate | `crates/languages/adapters/markdown` | 327 |
| language-crate | `crates/languages/adapters/python` | 2,421 |
| language-crate | `crates/languages/adapters/rust` | 1,369 |
| language-crate | `crates/languages/adapters/toml` | 340 |
| language-crate | `crates/languages/adapters/typescript` | 1,238 |
| sdk-crate | `crates/edges/sdk` | 553 |
| workflow-crate | `crates/workflows/query` | 909 |
| workflow-crate | `crates/workflows/validate` | 77 |
| **Total** | **24 crates** | **14,210** |

## Changes by rule and template

| Rule or template | Before | Added | Removed | Current |
|---|---:|---:|---:|---:|
| `idiomatic.arch/component-construction-at-root` | 2,364 | 0 | 0 | 2,364 |
| `idiomatic.arch/no-operation-dependency-params` | 1,661 | 0 | 0 | 1,661 |
| `idiomatic.arch/service-operations-on-traits` | 1,623 | 0 | 0 | 1,623 |
| `idiomatic.arch/role-construction-at-root` | 1,066 | 0 | 0 | 1,066 |
| `idiomatic.arch/crate-public-surface` | 680 | 0 | 0 | 680 |
| `idiomatic.arch/component-module` | 345 | 286 | 0 | 631 |
| `idiomatic.arch/behavior-role-name` | 626 | 0 | 0 | 626 |
| `idiomatic.arch/component-constructor(component-construction)#count` | 480 | 143 | 0 | 623 |
| `idiomatic.arch/concrete-service-implementation` | 476 | 0 | 0 | 476 |
| `idiomatic.arch/no-dependencies-in-data` | 382 | 0 | 0 | 382 |
| `idiomatic.ryo/contract/contract#template` | 324 | 0 | 0 | 324 |
| `idiomatic.ryo/language/language-domain-relations-collections-relations-syntax-tree(relation-module)#template` | 0 | 286 | 0 | 286 |
| `idiomatic.arch/domain-service-module` | 234 | 0 | 0 | 234 |
| `idiomatic.arch/no-collaborator-params` | 201 | 0 | 0 | 201 |
| `idiomatic.arch/kind-suffix` | 198 | 0 | 0 | 198 |
| `idiomatic.arch/contract-type-ownership` | 191 | 0 | 0 | 191 |
| `idiomatic.ryo/service-constructor-kit` | 175 | 0 | 0 | 175 |
| `idiomatic.ryo/language-crate/service-factory` | 172 | 0 | 0 | 172 |
| `idiomatic.ryo/relation-member/proof#count` | 0 | 143 | 0 | 143 |
| `idiomatic.ryo/language#closed` | 0 | 141 | 0 | 141 |
| `idiomatic.arch/domain-collection/member-construction` | 136 | 0 | 0 | 136 |
| `idiomatic.arch/executable-implements-role` | 133 | 0 | 0 | 133 |
| `idiomatic.ryo/benchmark/language-bench-provider#template` | 108 | 0 | 0 | 108 |
| `idiomatic.ryo/domain-benchmarks/service-suites` | 106 | 0 | 0 | 106 |
| `idiomatic.ryo/language/language-relations#template` | 90 | 0 | 0 | 90 |
| `idiomatic.ryo/provider-port#closed` | 0 | 67 | 0 | 67 |
| `idiomatic.arch/no-ignored-port-params` | 63 | 0 | 0 | 63 |
| `idiomatic.arch/collection/item-module#template` | 53 | 0 | 0 | 53 |
| `idiomatic.arch/port-layout` | 51 | 0 | 0 | 51 |
| `idiomatic.ryo/provider-implementation/implementation#template` | 0 | 51 | 0 | 51 |
| `idiomatic.arch/replay-covers-interface-methods` | 44 | 0 | 0 | 44 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter#template` | 41 | 0 | 0 | 41 |
| `idiomatic.arch/component-unit` | 39 | 0 | 0 | 39 |
| `idiomatic.arch/single-factory` | 38 | 0 | 0 | 38 |
| `idiomatic.ryo/language/language-outbound-syntax-fixtures-fake#template` | 36 | 0 | 0 | 36 |
| `idiomatic.arch/adapter/adapter#template` | 34 | 0 | 0 | 34 |
| `idiomatic.ryo/language/adapter-name` | 34 | 0 | 0 | 34 |
| `idiomatic.arch/idiomatic-rust/forbidden-suppression` | 33 | 0 | 0 | 33 |
| `idiomatic.arch/test-shape` | 20 | 10 | 0 | 30 |
| `idiomatic.ryo/provider-implementation#closed` | 0 | 28 | 0 | 28 |
| `idiomatic.arch/factory-calls` | 26 | 0 | 0 | 26 |
| `idiomatic.ryo/language/schemas-members` | 25 | 0 | 0 | 25 |
| `idiomatic.ryo/provider-fill-receivers` | 25 | 0 | 0 | 25 |
| `idiomatic.arch/factory-boundary` | 24 | 0 | 0 | 24 |
| `idiomatic.arch/behavior-implementation-name` | 21 | 0 | 0 | 21 |
| `idiomatic.arch/collection-members` | 20 | 0 | 0 | 20 |
| `idiomatic.arch/idiomatic-rust/module-cycles` | 19 | 0 | 0 | 19 |
| `idiomatic.ryo/contract/contract-factory(component-construction)#count` | 18 | 0 | 0 | 18 |
| `idiomatic.ryo/contract/contract-implements` | 18 | 0 | 0 | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter-test#template` | 18 | 0 | 0 | 18 |
| `idiomatic.arch/adapter-module#template` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/adapter/adapter-binding` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/adapter/adapter-name` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/interface#template` | 0 | 17 | 0 | 17 |
| `idiomatic.arch/port/adapters#template` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/crate-factory/constructor(boundary-construction)#count` | 15 | 0 | 0 | 15 |
| `idiomatic.ryo/contract(walk-contract)#closed` | 9 | 6 | 0 | 15 |
| `idiomatic.ryo/language/contract-module(walk-module)#template` | 15 | 0 | 0 | 15 |
| `idiomatic.arch/port#closed` | 11 | 1 | 0 | 12 |
| `idiomatic.arch/sdk/reexport-boundary` | 12 | 0 | 0 | 12 |
| `idiomatic.arch/nu-hex/outbound#template` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/nu-hex/role-filenames` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/port/fake#template` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/port/interface#template` | 11 | 0 | 0 | 11 |
| `idiomatic.ryo/domain-benchmarks#closed` | 0 | 11 | 0 | 11 |
| `idiomatic.arch/errors#template` | 0 | 10 | 0 | 10 |
| `idiomatic.arch/no-unwrap-or-default` | 9 | 0 | 0 | 9 |
| `idiomatic.arch/sdk/entry-module#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/file-recognition#closed` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/file-recognition/recognition-factory(component-construction)#count` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/contract-module(project-module)#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-domain-language#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-domain-syntax#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-factory(boundary-construction)#count` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-fixtures-contracts#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-lib#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/parser-factory(component-construction)#count` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/parser-factory(component-construction)#missing` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/recognition-owner` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/syntax-factory(syntax-component-construction)#count` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/provider-port/fake#template` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/workspace/provider-registration` | 9 | 0 | 0 | 9 |
| `idiomatic.arch/contract-operation-receiver` | 8 | 0 | 0 | 8 |
| `idiomatic.arch/import-directions` | 8 | 0 | 0 | 8 |
| `idiomatic.ryo/provider-port/fake#count` | 0 | 8 | 0 | 8 |
| `idiomatic.ryo/provider-port/fake-test#count` | 0 | 8 | 0 | 8 |
| `idiomatic.ryo/provider-port/fixtures#template` | 0 | 8 | 0 | 8 |
| `idiomatic.arch/concept-roles#closed` | 7 | 0 | 0 | 7 |
| `idiomatic.arch/domain-adapter/role-filenames` | 7 | 0 | 0 | 7 |
| `idiomatic.arch/no-reexports` | 7 | 0 | 0 | 7 |
| `idiomatic.ryo/contract(project-contract)#closed` | 1 | 6 | 0 | 7 |
| `idiomatic.arch/cli/command-module#template` | 6 | 0 | 0 | 6 |
| `idiomatic.ryo/domain-benchmarks/replay-wiring` | 6 | 0 | 0 | 6 |
| `idiomatic.ryo/provider-port/registry#template` | 0 | 6 | 0 | 6 |
| `idiomatic.arch/rust-crate#closed` | 0 | 5 | 0 | 5 |
| `idiomatic.arch/service-test(service-test)#count` | 5 | 0 | 0 | 5 |
| `idiomatic.arch/entry#closed` | 0 | 4 | 0 | 4 |
| `idiomatic.arch/entry/factory(component-construction)#count` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/schemas(adapter-schemas)#template` | 0 | 4 | 0 | 4 |
| `idiomatic.ryo/instruments-composed-at-edge` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/entry/composition-test#count` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/entry/connections#template` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/entry/connections-test#count` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/entry/entry#imports` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/idiomatic-rust/variants-benched` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/nu-hex/public-application-service` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/nu-hex/use-case-module#template` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/service-interface(interface)#count` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case#closed` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case/shared-behavior` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-fixture(use-case-contract)#count` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-ports` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-test#template` | 3 | 0 | 0 | 3 |
| `idiomatic.ryo/contract/reader-list#template` | 3 | 0 | 0 | 3 |
| `idiomatic.ryo/file-recognition/language-recognition-constants#template` | 3 | 0 | 0 | 3 |
| `tastemaker#ignore` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/adapter/schemas-members` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/case-expectation` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/cli/outcome-remedy#template` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/command/composition-test#count` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/command/factory(component-construction)#count` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/command/interface#count` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/entry/interface#count` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/idiomatic-rust/no-string-literals` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/interface-shape` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/one-type-per-name` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/sdk/verb-resolves` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/use-case/use-case-fixtures#count` | 2 | 0 | 0 | 2 |
| `idiomatic.ryo/language/language-fixture(unit-oracle)#template` | 0 | 2 | 0 | 2 |
| `idiomatic.ryo/provider-fixture-owners` | 0 | 2 | 0 | 2 |
| `idiomatic.arch/cli/entry-dispatch` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/command/connections#template` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/command/connections-test#count` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/composition-cases` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/file-length` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/idiomatic-rust/no-bare-integers` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/thin-command` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/use-case/use-case-fixtures#template` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/cli-crate/generate-registry` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/cli-crate/generated-registry` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/cli-crate/registry-proof` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/domain-benchmarks/suite-target(contract-target)#template` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/language/config-in-factory` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/provider-test-role(support-tables-fake)#count` | 0 | 1 | 0 | 1 |
| `idiomatic.ryo/service-takes-instruments` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/language/language-embedded-adapter#template` | 8 | 0 | 8 | 0 |
| `idiomatic.ryo/language/language-embedded-adapter-module#template` | 2 | 0 | 2 | 0 |
| `idiomatic.ryo/language/language-project-adapter#template` | 35 | 0 | 35 | 0 |
| `idiomatic.ryo/language/language-project-adapter-module#template` | 10 | 0 | 10 | 0 |
| **Total** | **13,002** | **1,263** | **55** | **14,210** |

## Hosted 0.1.6 checkpoint

The [pin change](https://github.com/idiomatic-sh/idiomatic/pull/825) reproduced 12,826 findings and 98 suppressions on 24 crates. The composed scaffold corrections add 99 findings with no removals or suppression changes. The [domain proof requirements](domain.md#executable-evidence) add another 113 with no removals. The [provider replay route](language.md#replay-dispatch) adds two in Python. The [constructor check](https://github.com/idiomatic-sh/idiomatic/pull/831) adds one for an unconstrained instrument type. Checking benchmark invocations adds 44 method findings. The total is **13,085 findings and 98 suppressions**.

| Crate design | Findings |
|---|---:|
| CLI | 387 |
| Domain adapter | 1,829 |
| Domain | 2,888 |
| Language provider | 6,468 |
| SDK | 535 |
| Workflow | 978 |

The constructor on `KindCheckService` accepts any instrument type. The operation bounds its type separately. The replay findings identify methods without a visible call path from a benchmark. For example, the walk benchmark defines `ProjectTables::witness` on a fake. A definition alone cannot establish a call to the service. Verify the real execution path before attributing missing measurements.

Python handles replay errors with an assertion and returns success from its selected branch. The rule requires the same direct result propagation as the other eight providers. This identifies two departures from the canonical shape without demonstrating a swallowed error.

The domain findings cover 58 missing allocation suites, 48 missing contract suites, six operator replay modules registered through direct path attributes instead of the package index and one contract target in RyoQL that lacks the canonical suite declaration. The six modules already exist. The wiring findings alone cannot establish whether a replay ran.

The local relation template now checks every captured relation. Python has 52 missing local declarations, TypeScript 36 and Rust two. This measures missing wiring in the local fixture module. Separate conformance tests have their own coverage. The other nine additions are six walk module declarations and three reader list declarations.

## Separate compiled evidence

In both default and all-feature runs the external Rust consumer reached 4,247 paths across 24 libraries. The proposed contracts exclude 3,426 paths (80.7%) and require 32 missing publications. The code has yet to remove these exports. The original signature audit stopped on 62 unresolved or private links in operators. Repairing documentation without changing executable Rust unblocked both configurations. Each found 24 missing public `factory::new` entry points and 4,462 out-of-contract references from 3,352 signature owners to 1,098 distinct targets. Keep these results separate from TM diagnostics and reachable paths.

| Library owning the signature | Out-of-contract references |
|---|---:|
| Language interface | 1,110 |
| Relations | 956 |
| Operators | 521 |
| Query workflow | 520 |
| Engine | 377 |
| RyoQL | 329 |
| Remaining libraries | 649 |
| **Total** | **4,462** |

Group changes by contract before changing callers. For example, 425 references point to `RelationsItem`. A shared cause can account for many diagnostics. Recount after each change. Only the consumer check establishes how many previously reachable paths actually disappeared.
