# Ryo architecture inventory

Hosted TM 0.1.4 checked [e13aab094](https://github.com/idiomatic-sh/idiomatic/commit/e13aab094b14810ceb959abe341bfcff51d22061) with the revised manifest and versioned rules. The production tree is identical to [the earlier scan](https://github.com/idiomatic-sh/idiomatic/blob/7a555f648a123c88abbc0b67a7264dfbef4f8cac/tools/perf/e2e-gate/specs/inventory.md). This is the committed checkpoint. Earlier local production edits are excluded.

There are **9,947 findings across 2,068 paths** and **94 suppressions**. One component can trigger multiple checks. The earlier total was 7,310. Matching by rule, path and fingerprint shows 2,658 additions and 21 removals. Changed diagnostic identities count on both sides. These counts measure changes in enforcement.

The first five increases account for 2,089 findings. The role-based construction rule added 806, required factory files added 517, implementation privacy added 359, construction location added 271 and collection item construction added 136. The old port factory naming rule accounts for 19 removals and use-case module checks for two. Three former benchmark suppressions now trigger unused-ignore errors.

## Crate inventory

| Crate family | Crate | Findings |
|---|---|---:|
| cli-crate | `crates/edges/cli` | 423 |
| domain-adapter-crate | `crates/engine` | 787 |
| domain-adapter-crate | `crates/kernel/table/adapters/store` | 127 |
| domain-adapter-crate | `crates/languages/interface` | 605 |
| domain-crate | `crates/kernel/operators` | 1,364 |
| domain-crate | `crates/kernel/plan` | 343 |
| domain-crate | `crates/kernel/programs` | 106 |
| domain-crate | `crates/kernel/relations` | 369 |
| domain-crate | `crates/kernel/ryoql` | 158 |
| domain-crate | `crates/kernel/symbols` | 62 |
| domain-crate | `crates/kernel/table/interface` | 99 |
| domain-crate | `crates/kernel/tree` | 72 |
| language-crate | `crates/languages/adapters/css` | 190 |
| language-crate | `crates/languages/adapters/go` | 460 |
| language-crate | `crates/languages/adapters/html` | 200 |
| language-crate | `crates/languages/adapters/json` | 160 |
| language-crate | `crates/languages/adapters/markdown` | 210 |
| language-crate | `crates/languages/adapters/python` | 1,081 |
| language-crate | `crates/languages/adapters/rust` | 843 |
| language-crate | `crates/languages/adapters/toml` | 243 |
| language-crate | `crates/languages/adapters/typescript` | 527 |
| sdk-crate | `crates/edges/sdk` | 553 |
| workflow-crate | `crates/workflows/query` | 889 |
| workflow-crate | `crates/workflows/validate` | 76 |
| **Total** | **24 crates** | **9,947** |

## Changes by rule and template

| Rule or template | Before | Added | Removed | Current |
|---|---:|---:|---:|---:|
| `idiomatic.arch/no-operation-dependency-params` | 1,586 | 0 | 0 | 1,586 |
| `idiomatic.arch/role-construction-at-root` | 485 | 806 | 0 | 1,291 |
| `idiomatic.arch/service-operations-on-traits` | 1,184 | 0 | 0 | 1,184 |
| `idiomatic.arch/component-construction-at-root` | 487 | 271 | 0 | 758 |
| `idiomatic.arch/behavior-role-name` | 733 | 0 | 0 | 733 |
| `idiomatic.arch/crate-public-surface` | 697 | 0 | 0 | 697 |
| `idiomatic.arch/component-constructor(component-construction)#count` | 0 | 517 | 0 | 517 |
| `idiomatic.arch/concrete-service-implementation` | 457 | 0 | 0 | 457 |
| `idiomatic.arch/no-dependencies-in-data` | 399 | 0 | 0 | 399 |
| `idiomatic.arch/component-module` | 0 | 359 | 0 | 359 |
| `idiomatic.ryo/contract/contract#template` | 315 | 9 | 0 | 324 |
| `idiomatic.arch/contract-type-ownership` | 204 | 0 | 0 | 204 |
| `idiomatic.arch/kind-suffix` | 163 | 0 | 0 | 163 |
| `idiomatic.arch/domain-collection/member-construction` | 0 | 136 | 0 | 136 |
| `idiomatic.ryo/benchmark/language-bench-provider#template` | 108 | 0 | 0 | 108 |
| `idiomatic.arch/executable-implements-role` | 99 | 0 | 0 | 99 |
| `idiomatic.arch/idiomatic-rust/forbidden-suppression` | 0 | 63 | 0 | 63 |
| `idiomatic.arch/collection/item-module#template` | 0 | 53 | 0 | 53 |
| `idiomatic.arch/port-layout` | 0 | 51 | 0 | 51 |
| `idiomatic.arch/no-ignored-port-params` | 42 | 0 | 0 | 42 |
| `idiomatic.arch/no-dyn-trait` | 0 | 39 | 0 | 39 |
| `idiomatic.arch/single-factory` | 0 | 38 | 0 | 38 |
| `idiomatic.arch/adapter/adapter#template` | 17 | 17 | 0 | 34 |
| `idiomatic.arch/factory-calls` | 0 | 26 | 0 | 26 |
| `idiomatic.arch/behavior-implementation-name` | 25 | 0 | 0 | 25 |
| `idiomatic.arch/factory-boundary` | 24 | 0 | 0 | 24 |
| `idiomatic.ryo/language/language-project-adapter#template` | 9 | 15 | 0 | 24 |
| `idiomatic.ryo/service-constructor-kit` | 22 | 0 | 0 | 22 |
| `idiomatic.arch/collection-members` | 20 | 0 | 0 | 20 |
| `idiomatic.arch/test-shape` | 0 | 20 | 0 | 20 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter#template` | 6 | 13 | 0 | 19 |
| `idiomatic.ryo/contract/contract-implements` | 18 | 0 | 0 | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter-test#template` | 18 | 0 | 0 | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-fixtures-fake#template` | 18 | 0 | 0 | 18 |
| `idiomatic.arch/adapter-module#template` | 0 | 17 | 0 | 17 |
| `idiomatic.arch/adapter/adapter-binding` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/adapter/adapter-name` | 17 | 0 | 0 | 17 |
| `idiomatic.arch/port/adapters#template` | 0 | 17 | 0 | 17 |
| `idiomatic.arch/crate-factory/constructor(boundary-construction)#count` | 15 | 0 | 0 | 15 |
| `idiomatic.arch/sdk/entry-module#template` | 4 | 10 | 0 | 14 |
| `idiomatic.arch/sdk/reexport-boundary` | 1 | 12 | 0 | 13 |
| `idiomatic.arch/nu-hex/outbound#template` | 0 | 11 | 0 | 11 |
| `idiomatic.arch/nu-hex/role-filenames` | 0 | 11 | 0 | 11 |
| `idiomatic.arch/port#closed` | 0 | 11 | 0 | 11 |
| `idiomatic.arch/port/fake#template` | 11 | 0 | 0 | 11 |
| `idiomatic.arch/port/interface#template` | 11 | 0 | 0 | 11 |
| `idiomatic.ryo/language/language-project-adapter-module#template` | 0 | 10 | 0 | 10 |
| `idiomatic.arch/component-constructor(component-construction)#missing` | 0 | 9 | 0 | 9 |
| `idiomatic.arch/component-constructor(syntax-component-construction)#count` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/contract(walk-contract)#closed` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/contract-module(project-module)#template` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/language/contract-module(walk-module)#template` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/language/language-domain-language#template` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/language/language-domain-syntax#template` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/language/language-factory(boundary-construction)#count` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-fixtures-contracts#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-lib#template` | 9 | 0 | 0 | 9 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters#template` | 0 | 9 | 0 | 9 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library#template` | 0 | 9 | 0 | 9 |
| `idiomatic.arch/no-unwrap-or-default` | 8 | 0 | 0 | 8 |
| `idiomatic.ryo/language/language-embedded-adapter#template` | 4 | 2 | 0 | 6 |
| `idiomatic.arch/subconcept/role(service-test)#count` | 0 | 5 | 0 | 5 |
| `idiomatic.arch/cli/command-module#template` | 0 | 4 | 0 | 4 |
| `idiomatic.arch/entry/factory(component-construction)#count` | 0 | 4 | 0 | 4 |
| `idiomatic.arch/entry/interface#count` | 0 | 4 | 0 | 4 |
| `idiomatic.arch/idiomatic-rust/module-cycles` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/no-reexports` | 4 | 0 | 0 | 4 |
| `idiomatic.arch/sdk/verb-resolves` | 0 | 4 | 0 | 4 |
| `idiomatic.arch/idiomatic-rust/variants-benched` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/nu-hex/public-application-service` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/nu-hex/use-case-module#template` | 5 | 0 | 2 | 3 |
| `idiomatic.arch/service-interface(interface)#count` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/use-case#closed` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-fixture(use-case-contract)#count` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/use-case/use-case-ports` | 0 | 3 | 0 | 3 |
| `tastemaker#ignore` | 0 | 3 | 0 | 3 |
| `idiomatic.arch/adapter/schemas-members` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/cli/outcome-remedy#template` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/command/factory(component-construction)#count` | 0 | 2 | 0 | 2 |
| `idiomatic.arch/command/interface#count` | 0 | 2 | 0 | 2 |
| `idiomatic.arch/no-collaborator-params` | 2 | 0 | 0 | 2 |
| `idiomatic.arch/use-case/use-case-fixtures#count` | 0 | 2 | 0 | 2 |
| `idiomatic.ryo/language/language-embedded-adapter-module#template` | 0 | 2 | 0 | 2 |
| `idiomatic.arch/adapter/adapter-owns-no-adapter` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/cli/entry-dispatch` | 0 | 1 | 0 | 1 |
| `idiomatic.arch/domain-adapter#closed` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/domain-adapter/role-filenames` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/file-length` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/idiomatic-rust/no-string-literals` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/import-directions` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/sdk/resource#template` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/test-imports` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/validation-at-edges` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/contract(project-contract)#closed` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/domain-benchmarks#closed` | 1 | 0 | 0 | 1 |
| `idiomatic.ryo/language/config-in-factory` | 0 | 1 | 0 | 1 |
| `idiomatic.ryo/language/language-test-support(support-root)#template` | 1 | 0 | 0 | 1 |
| `idiomatic.arch/port/factory-name` | 19 | 0 | 19 | 0 |
| **Total** | **7,310** | **2,658** | **21** | **9,947** |

## Separate compiled evidence

In both default and all-feature runs the external Rust consumer reached 4,376 import paths. The proposed contracts exclude 3,544 of them (81.0%). The 27 missing publications include all 24 crate factories. The signature check independently identified 4,666 references outside their owning contracts. Do not add these totals to the TM scan. The production migration has yet to remove those paths.

The [project plan](../PLAN.md) tracks release checks and the required rescan using the next hosted TM binary.
