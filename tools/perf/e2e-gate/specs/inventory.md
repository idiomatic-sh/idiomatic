# Ryo architecture inventory

Hosted TM 0.1.4 scanned the untouched [#808 crate sources](https://github.com/idiomatic-sh/idiomatic/tree/65f1a23b39d0110bd9c12457f4a09ff2fb20057b/projects/ryo/crates) with [the earlier definitions](https://github.com/idiomatic-sh/idiomatic/commit/ee351337d44af3ad9687e9497e4fd3fe732a7bde) and [the revised definitions](https://github.com/idiomatic-sh/idiomatic/commit/a8c4d8324601ac2c76f77aa2593a653b7c84d9c7). The source tree hash was identical for both runs. The development checkpoint's 10,400 findings came from a different source tree.

The same-source scan moved from **12,749 to 12,819 findings across 2,088 paths**. TM separately reported 98 suppressions. A single defect can trigger several findings. The table compares the rule, path and fingerprint, so a changed diagnostic identity appears on both sides.

## Hosted 0.1.6 checkpoint

The [pin change](https://github.com/idiomatic-sh/idiomatic/pull/825) reproduced 12,826 findings and 98 suppressions on 24 crates. The composed scaffold corrections add 99 findings with no removals or suppression changes. The [domain proof requirements](domain.md#executable-evidence) add another 113 with no removals. The total is **13,038 findings and 98 suppressions**. The earlier per-crate comparison below is historical.

| Crate design | Findings |
|---|---:|
| CLI | 387 |
| Domain adapter | 1,788 |
| Domain | 2,886 |
| Language provider | 6,466 |
| SDK | 535 |
| Workflow | 976 |

The new findings cover 58 missing allocation suites, 48 missing contract suites, six operator replay modules registered through direct path attributes instead of the package index and one contract target in RyoQL that lacks the canonical suite declaration. The six modules already exist. The wiring findings alone cannot establish whether a replay ran.

The local relation template now checks every captured relation. Python has 52 missing local declarations, TypeScript 36 and Rust two. This measures missing wiring in the local fixture module. Separate conformance tests have their own coverage. The other nine additions are six walk module declarations and three reader list declarations.

## Crate inventory

| Crate family | Crate | Findings |
|---|---|---:|
| cli-crate | `crates/edges/cli` | 387 |
| domain-adapter-crate | `crates/engine` | 833 |
| domain-adapter-crate | `crates/kernel/table/adapters/store` | 278 |
| domain-adapter-crate | `crates/languages/interface` | 659 |
| domain-crate | `crates/kernel/operators` | 1,469 |
| domain-crate | `crates/kernel/plan` | 413 |
| domain-crate | `crates/kernel/programs` | 114 |
| domain-crate | `crates/kernel/relations` | 375 |
| domain-crate | `crates/kernel/ryoql` | 176 |
| domain-crate | `crates/kernel/symbols` | 65 |
| domain-crate | `crates/kernel/table/interface` | 102 |
| domain-crate | `crates/kernel/tree` | 77 |
| language-crate | `crates/languages/adapters/css` | 267 |
| language-crate | `crates/languages/adapters/go` | 858 |
| language-crate | `crates/languages/adapters/html` | 271 |
| language-crate | `crates/languages/adapters/json` | 217 |
| language-crate | `crates/languages/adapters/markdown` | 273 |
| language-crate | `crates/languages/adapters/python` | 2,009 |
| language-crate | `crates/languages/adapters/rust` | 1,150 |
| language-crate | `crates/languages/adapters/toml` | 344 |
| language-crate | `crates/languages/adapters/typescript` | 978 |
| sdk-crate | `crates/edges/sdk` | 535 |
| workflow-crate | `crates/workflows/query` | 895 |
| workflow-crate | `crates/workflows/validate` | 74 |
| **Total** | **24 crates** | **12,819** |

## Changes by rule and template

| Rule or template | Before | Added | Removed | Current |
|---|---:|---:|---:|---:|
| `idiomatic.arch/component-construction-at-root` | 2,361 | 0 | 0 | 2,361 |
| `idiomatic.arch/no-operation-dependency-params` | 1,693 | 0 | 0 | 1,693 |
| `idiomatic.arch/service-operations-on-traits` | 1,645 | 0 | 0 | 1,645 |
| `idiomatic.arch/role-construction-at-root` | 1,065 | 0 | 0 | 1,065 |
| `idiomatic.arch/crate-public-surface` | 676 | 0 | 0 | 676 |
| `idiomatic.arch/behavior-role-name` | 628 | 0 | 0 | 628 |
| `idiomatic.arch/component-constructor(component-construction)#count` | 480 | 0 | 0 | 480 |
| `idiomatic.arch/concrete-service-implementation` | 476 | 0 | 0 | 476 |
| `idiomatic.arch/no-dependencies-in-data` | 390 | 0 | 0 | 390 |
| `idiomatic.arch/component-module` | 345 | 0 | 0 | 345 |
| `idiomatic.ryo/contract/contract#template` | 324 | 0 | 0 | 324 |
| `idiomatic.arch/domain-service-module` | 234 | 0 | 0 | 234 |
| `idiomatic.arch/kind-suffix` | 198 | 0 | 0 | 198 |
| `idiomatic.arch/no-collaborator-params` | 198 | 0 | 0 | 198 |
| `idiomatic.arch/contract-type-ownership` | 190 | 0 | 0 | 190 |
| `idiomatic.ryo/service-constructor-kit` | 175 | 0 | 0 | 175 |
| `idiomatic.ryo/language-crate/service-factory` | 172 | 0 | 0 | 172 |
| `idiomatic.arch/domain-collection/member-construction` | 136 | 0 | 0 | 136 |
| `idiomatic.arch/executable-implements-role` | 133 | 0 | 0 | 133 |
| `idiomatic.ryo/benchmark/language-bench-provider#template` | 108 | 0 | 0 | 108 |
| `idiomatic.arch/idiomatic-rust/forbidden-suppression` | 66 | 0 | 0 | 66 |
| `idiomatic.arch/no-ignored-port-params` | 63 | 0 | 0 | 63 |
| `idiomatic.arch/collection/item-module#template` | 53 | 0 | 0 | 53 |
| `idiomatic.arch/port-layout` | 51 | 0 | 0 | 51 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter#template` | 41 | 0 | 0 | 41 |
| `idiomatic.arch/component-unit` | 0 | 39 | 0 | 39 |
| `idiomatic.arch/no-dyn-trait` | 39 | 0 | 0 | 39 |
| `idiomatic.arch/single-factory` | 38 | 0 | 0 | 38 |
| `idiomatic.ryo/language/language-outbound-syntax-fixtures-fake#template` | 36 | 0 | 0 | 36 |
| `idiomatic.ryo/language/language-project-adapter#template` | 35 | 0 | 0 | 35 |
| `idiomatic.arch/adapter/adapter#template` | 34 | 0 | 0 | 34 |
| `idiomatic.ryo/language/adapter-name` | 34 | 0 | 0 | 34 |
| `idiomatic.arch/factory-calls` | 26 | 0 | 0 | 26 |
| `idiomatic.ryo/language/schemas-members` | 25 | 0 | 0 | 25 |
| `idiomatic.ryo/provider-fill-receivers` | 25 | 0 | 0 | 25 |
| `idiomatic.arch/factory-boundary` | 24 | 0 | 0 | 24 |
| `idiomatic.arch/behavior-implementation-name` | 23 | 0 | 0 | 23 |
| `idiomatic.arch/collection-members` | 20 | 0 | 0 | 20 |
| `idiomatic.arch/test-shape` | 20 | 0 | 0 | 20 |
| `idiomatic.ryo/contract/contract-factory(component-construction)#count` | 18 | 0 | 0 | 18 |
| `idiomatic.ryo/contract/contract-implements` | 18 | 0 | 0 | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter-test#template` | 18 | 0 | 0 | 18 |
| `idiomatic.arch/adapter-module#template` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/adapter/adapter-binding` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/adapter/adapter-name` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/port/adapters#template` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/crate-factory/constructor(boundary-construction)#count` | 15 | 0 | 0 | 15 |
| `idiomatic.arch/sdk/reexport-boundary` | 12 | 0 | 0 | 12 |
| `idiomatic.arch/nu-hex/outbound#template` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/nu-hex/role-filenames` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/port#closed` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/port/fake#template` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/port/interface#template` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/sdk/entry-module#template` | 8 | 3 | 0 | 11 |
| `idiomatic.ryo/language/language-project-adapter-module#template` | 10 | 0 | 0 | 10 |
| `idiomatic.arch/no-unwrap-or-default` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/contract(walk-contract)#closed` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/file-recognition#closed` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/file-recognition/recognition-factory(component-construction)#count` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/contract-module(project-module)#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/contract-module(walk-module)#template` | 9 | 0 | 0 | 9 |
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
| `idiomatic.ryo/workspace/provider-registration` | 0 | 9 | 0 | 9 |
| `idiomatic.arch/contract-operation-receiver` | 8 | 0 | 0 | 8 |
| `idiomatic.ryo/language/language-embedded-adapter#template` | 8 | 0 | 0 | 8 |
| `idiomatic.arch/concept-roles#closed` | 7 | 0 | 0 | 7 |
| `idiomatic.arch/domain-adapter/role-filenames` | 7 | 0 | 0 | 7 |
| `idiomatic.arch/cli/command-module#template` | 4 | 2 | 0 | 6 |
| `idiomatic.arch/subconcept/role(service-test)#count` | 5 | 0 | 0 | 5 |
| `idiomatic.arch/entry/factory(component-construction)#count` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/entry/interface#count` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/sdk/verb-resolves` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/entry/composition-test#count` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/entry/connections#template` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/entry/connections-test#count` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/idiomatic-rust/variants-benched` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/nu-hex/public-application-service` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/nu-hex/use-case-module#template` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/service-interface(interface)#count` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case#closed` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-fixture(use-case-contract)#count` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-ports` | 3 | 0 | 0 | 3 |
| `idiomatic.ryo/file-recognition/language-recognition-constants#template` | 3 | 0 | 0 | 3 |
| `tastemaker#ignore` | 3 | 0 | 0 | 3 |
| `idiomatic.arch/adapter/schemas-members` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/cli/outcome-remedy#template` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/command/composition-test#count` | 0 | 2 | 0 | 2 |
| `idiomatic.arch/command/factory(component-construction)#count` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/command/interface#count` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/use-case/use-case-fixtures#count` | 2 | 0 | 0 | 2 |
| `idiomatic.ryo/language/language-embedded-adapter-module#template` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/cli/entry-dispatch` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/command/connections#template` | 0 | 1 | 0 | 1 |
| `idiomatic.arch/command/connections-test#count` | 0 | 1 | 0 | 1 |
| `idiomatic.arch/composition-cases` | 0 | 1 | 0 | 1 |
| `idiomatic.ryo/cli-crate/generate-registry` | 0 | 1 | 0 | 1 |
| `idiomatic.ryo/cli-crate/generated-registry` | 0 | 1 | 0 | 1 |
| `idiomatic.ryo/cli-crate/registry-proof` | 0 | 1 | 0 | 1 |
| `idiomatic.ryo/contract(project-contract)#closed` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/language/config-in-factory` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/language/language-test-support(support-root)#template` | 1 | 0 | 0 | 1 |
| **Total** | **12,749** | **70** | **0** | **12,819** |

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
