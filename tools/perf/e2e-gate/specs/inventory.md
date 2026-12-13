# Ryo architecture inventory

Release TM 0.1.4 on the clean checkpoint. The counts are diagnostics, so one root cause can produce several findings. Suppressions are separate.

| Crate family | Crate | Findings |
|---|---|---:|
| cli-crate | `crates/edges/cli` | 81 |
| domain-adapter-crate | `crates/engine` | 733 |
| domain-adapter-crate | `crates/kernel/table/adapters/store` | 109 |
| domain-adapter-crate | `crates/languages/interface` | 523 |
| domain-crate | `crates/kernel/operators` | 1,231 |
| domain-crate | `crates/kernel/plan` | 291 |
| domain-crate | `crates/kernel/programs` | 96 |
| domain-crate | `crates/kernel/relations` | 270 |
| domain-crate | `crates/kernel/ryoql` | 137 |
| domain-crate | `crates/kernel/symbols` | 55 |
| domain-crate | `crates/kernel/table/interface` | 94 |
| domain-crate | `crates/kernel/tree` | 65 |
| language-crate | `crates/languages/adapters/css` | 109 |
| language-crate | `crates/languages/adapters/go` | 226 |
| language-crate | `crates/languages/adapters/html` | 109 |
| language-crate | `crates/languages/adapters/json` | 92 |
| language-crate | `crates/languages/adapters/markdown` | 123 |
| language-crate | `crates/languages/adapters/python` | 611 |
| language-crate | `crates/languages/adapters/rust` | 347 |
| language-crate | `crates/languages/adapters/toml` | 138 |
| language-crate | `crates/languages/adapters/typescript` | 270 |
| sdk-crate | `crates/edges/sdk` | 132 |
| workflow-crate | `crates/workflows/query` | 660 |
| workflow-crate | `crates/workflows/validate` | 33 |
| **Total** | **24 crates** | **6,535** |

TM separately reported 97 suppressions.

## Every rule and template

| Rule or template | Findings |
|---|---:|
| `idiomatic.arch/no-operation-dependency-params` | 1,457 |
| `idiomatic.arch/service-operations-on-traits` | 1,184 |
| `idiomatic.arch/behavior-role-name` | 733 |
| `idiomatic.arch/crate-public-surface` | 676 |
| `idiomatic.arch/concrete-service-implementation` | 457 |
| `idiomatic.arch/no-dependencies-in-data` | 399 |
| `idiomatic.ryo/contract/contract#template` | 315 |
| `idiomatic.arch/contract-type-ownership` | 225 |
| `idiomatic.arch/component-construction-at-root` | 190 |
| `idiomatic.arch/kind-suffix` | 163 |
| `idiomatic.arch/role-construction-at-root` | 119 |
| `idiomatic.ryo/benchmark/language-bench-provider#template` | 108 |
| `idiomatic.arch/executable-implements-role` | 99 |
| `idiomatic.ryo/language/language-lib#template` | 54 |
| `idiomatic.arch/no-ignored-port-params` | 42 |
| `idiomatic.arch/behavior-implementation-name` | 25 |
| `idiomatic.ryo/service-constructor-kit` | 22 |
| `idiomatic.arch/collection-members` | 20 |
| `idiomatic.ryo/language/worker-construction` | 19 |
| `idiomatic.arch/port/factory-name` | 19 |
| `idiomatic.ryo/contract/contract-implements` | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter-test#template` | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-fixtures-fake#template` | 18 |
| `idiomatic.arch/adapter/adapter#template` | 17 |
| `idiomatic.arch/adapter/adapter-binding` | 17 |
| `idiomatic.arch/adapter/adapter-name` | 17 |
| `idiomatic.arch/port/fake#template` | 11 |
| `idiomatic.arch/port/interface#template` | 11 |
| `idiomatic.ryo/language/language-fixtures-contracts#template` | 9 |
| `idiomatic.ryo/contract(walk-contract)#closed` | 9 |
| `idiomatic.ryo/language/language-project-adapter#template` | 9 |
| `idiomatic.arch/no-unwrap-or-default` | 8 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter#template` | 6 |
| `idiomatic.arch/nu-hex/use-case-module#template` | 5 |
| `idiomatic.arch/sdk/entry-module#template` | 4 |
| `idiomatic.arch/idiomatic-rust/module-cycles` | 4 |
| `idiomatic.arch/no-reexports` | 4 |
| `idiomatic.ryo/language/language-embedded-adapter#template` | 4 |
| `idiomatic.arch/cli/outcome-remedy#template` | 2 |
| `idiomatic.arch/no-collaborator-params` | 2 |
| `idiomatic.arch/construction-root-placement` | 2 |
| `idiomatic.arch/adapter/schemas-members` | 2 |
| `idiomatic.arch/sdk/resource#template` | 1 |
| `idiomatic.arch/sdk/reexport-boundary` | 1 |
| `idiomatic.ryo/domain-benchmarks#closed` | 1 |
| `idiomatic.arch/idiomatic-rust/no-string-literals` | 1 |
| `idiomatic.arch/import-directions` | 1 |
| `idiomatic.arch/validation-at-edges` | 1 |
| `idiomatic.arch/rust-crate/crate-root#template` | 1 |
| `idiomatic.ryo/contract(project-contract)#closed` | 1 |
| `idiomatic.ryo/language/language-test-support(support-root)#template` | 1 |
| `idiomatic.arch/file-length` | 1 |
| `idiomatic.arch/adapter/adapter-owns-no-adapter` | 1 |
| `idiomatic.arch/test-imports` | 1 |
