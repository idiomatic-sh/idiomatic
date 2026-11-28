# Tastemaker entries for the new tree (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

The exact lines of `crates/ryo/tastemaker.toml` (paths relative to `crates/ryo/`) that the 23 drafted crates need, and every existing entry that must be re-pointed or needs a new version of a shared definition. Folders follow PLAN section 4: `crates/{domain,application,outbound,languages,inbound,edges}/<package>`; the tools move to the repository's top-level `tools/` and its manifest. Written from tm-rules.md (trunk 2a207464c) and the sheets' IMPORTS lines; nothing was run.

Owner, 28 Nov: the eight logic-only crates (table, tree, symbols, relations, operators, ryoql, plan, programs) get their `crate-<name>` entry and their package allowlist now; their `nu-hex-<name>` entries are PENDING ("for the logic only crates we need to have a tiny set of design primitives"): a separate pass names the primitive set and the spec that places it. The other 15 get both.

## 1. Workspace and variables (re-point lines 8 and 9)

```toml
variables = { internal-packages = ["idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts", "idiomatic-sh-ryo", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-css", "idiomatic-sh-ryo-describe", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-project", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-python-ruff-benchmark", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-rust-clippy-benchmark", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-typescript", "idiomatic-sh-ryo-validate"] }
workspace = { name = "ryo", members = ["crates/domain/*", "crates/application/*", "crates/outbound/*", "crates/inbound/*", "crates/edges/*", "crates/languages/*"], rules-exclude = ["crates/languages/*/tests/fixtures/relations/*/input.*", "**/tests/fixtures/suite/**/*.*", "**/tests/fixtures/standard/**/*.*", "**/tests/fixtures/corpus/**/*.*", "crates/languages/idiomatic-sh-ryo-go/tests/fixtures/manifests/workspace/skip/**", "crates/languages/*/tests/fixtures/manifests/invalid-*/**"], dependencies = [{ package = "idiomatic.arch", path = "../../tastemaker" }, { package = "idiomatic.ryo", path = "tastemaker" }] }
```

Was: line 8 listed `idiomatic-sh-ryo-core`, `-execution`, `-execution-domain`, `-executor`, `-matching`, `-query_language`, `-values` (gone) and none of the 17 new packages; line 9 named `crates/execution`, `crates/execution_domain`, `crates/sdk`, `languages/*`.

## 2. One entry set per crate (23)

### domain/table

```toml
{ alias = "crate-table", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-table"], params = { package = "idiomatic-sh-ryo-table", library = "ryo_table", binary = "absent", distribution = "absent" }, description = "The `table` crate (domain): what a table is, in logical words: columns, kinds, rows, cells, and the store contract." },
# nu-hex-table: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-table/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [] }, description = "table depends only on the crates its sheet imports, under any binding." },
```

### domain/tree

```toml
{ alias = "crate-tree", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-tree"], params = { package = "idiomatic-sh-ryo-tree", library = "ryo_tree", binary = "absent", distribution = "absent" }, description = "The `tree` crate (domain): the syntax tree of one file and its one-pass writer." },
# nu-hex-tree: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-tree/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table"] }, description = "tree depends only on the crates its sheet imports, under any binding." },
```

### domain/symbols

```toml
{ alias = "crate-symbols", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-symbols"], params = { package = "idiomatic-sh-ryo-symbols", library = "ryo_symbols", binary = "absent", distribution = "absent" }, description = "The `symbols` crate (domain): the run's dictionary: text to one dense number and back." },
# nu-hex-symbols: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-symbols/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [] }, description = "symbols depends only on the crates its sheet imports, under any binding." },
```

### domain/relations

```toml
{ alias = "crate-relations", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-relations"], params = { package = "idiomatic-sh-ryo-relations", library = "ryo_relations", binary = "absent", distribution = "absent" }, description = "The `relations` crate (domain): the catalog of relations, their columns and the typed cells." },
# nu-hex-relations: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-relations/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree"] }, description = "relations depends only on the crates its sheet imports, under any binding." },
{ rule = "idiomatic.arch/catalog-lists-every-item", include = ["crates/domain/idiomatic-sh-ryo-relations/src/domain/relations/collections/relations.rs", "crates/domain/idiomatic-sh-ryo-relations/src/domain/catalog/service.rs"], params = { collection = ["crates/domain/idiomatic-sh-ryo-relations/src/domain/relations/collections/relations.rs"], catalog = ["crates/domain/idiomatic-sh-ryo-relations/src/domain/catalog/service.rs"], except = ["interface"] } },  # re-point of line 72 (inner paths as at the tip until the logic-crate pattern lands)
```

### domain/operators

```toml
{ alias = "crate-operators", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-operators"], params = { package = "idiomatic-sh-ryo-operators", library = "ryo_operators", binary = "absent", distribution = "absent" }, description = "The `operators` crate (domain): what every query operator means, preparing and running a plan's steps." },
# nu-hex-operators: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-operators/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols"] }, description = "operators depends only on the crates its sheet imports, under any binding." },
{ rule = "idiomatic.arch/operator-meaning-once", include = ["crates/domain/idiomatic-sh-ryo-operators/src/**"], exclude = ["**/*_test.rs", "**/fixtures.rs", "**/fixtures/**", "**/acceptance.rs"], params = { calls = ["{OperatorCall,*::OperatorCall}::*"] } },  # re-point of line 69 (engine-calls as at the tip)
```

### domain/ryoql

```toml
{ alias = "crate-ryoql", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-ryoql"], params = { package = "idiomatic-sh-ryo-ryoql", library = "ryo_ryoql", binary = "absent", distribution = "absent" }, description = "The `ryoql` crate (domain): RyoQL: query text to a checked program or a located refusal." },
# nu-hex-ryoql: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-ryoql/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators"] }, description = "ryoql depends only on the crates its sheet imports, under any binding." },
```

### domain/plan

```toml
{ alias = "crate-plan", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-plan"], params = { package = "idiomatic-sh-ryo-plan", library = "ryo_plan", binary = "absent", distribution = "absent" }, description = "The `plan` crate (domain): one plan of shared steps per request, its cut and its crossings." },
# nu-hex-plan: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-plan/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql"] }, description = "plan depends only on the crates its sheet imports, under any binding." },
```

### domain/programs

```toml
{ alias = "crate-programs", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-programs"], params = { package = "idiomatic-sh-ryo-programs", library = "ryo_programs", binary = "absent", distribution = "absent" }, description = "The `programs` crate (domain): a lint call's rules prepared once, frozen and shared by every worker." },
# nu-hex-programs: PENDING, logic-only crate (owner, 28 Nov): the primitive set and its spec replace the nu-hex placement here.
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-programs/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan"] }, description = "programs depends only on the crates its sheet imports, under any binding." },
```

### application/screen

```toml
{ alias = "crate-screen", spec = "idiomatic.arch/crate", include = ["crates/application/idiomatic-sh-ryo-screen"], params = { package = "idiomatic-sh-ryo-screen", library = "ryo_screen", binary = "absent", distribution = "absent" }, description = "The `screen` crate (application): per file, which rules can find anything." },
{ alias = "nu-hex-screen", spec = "idiomatic.arch/nu-hex", include = ["crates/application/idiomatic-sh-ryo-screen"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `screen` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/application/idiomatic-sh-ryo-screen/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-language"] }, description = "screen depends only on the crates its sheet imports, under any binding." },
```

### application/execute

```toml
{ alias = "crate-execute", spec = "idiomatic.arch/crate", include = ["crates/application/idiomatic-sh-ryo-execute"], params = { package = "idiomatic-sh-ryo-execute", library = "ryo_execute", binary = "absent", distribution = "absent" }, description = "The `execute` crate (application): one file's rules run, its findings handed back." },
{ alias = "nu-hex-execute", spec = "idiomatic.arch/nu-hex", include = ["crates/application/idiomatic-sh-ryo-execute"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `execute` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/application/idiomatic-sh-ryo-execute/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-corpus"] }, description = "execute depends only on the crates its sheet imports, under any binding." },
```

### application/project

```toml
{ alias = "crate-project", spec = "idiomatic.arch/crate", include = ["crates/application/idiomatic-sh-ryo-project"], params = { package = "idiomatic-sh-ryo-project", library = "ryo_project", binary = "absent", distribution = "absent" }, description = "The `project` crate (application): the rules that look across files." },
{ alias = "nu-hex-project", spec = "idiomatic.arch/nu-hex", include = ["crates/application/idiomatic-sh-ryo-project"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `project` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/application/idiomatic-sh-ryo-project/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-corpus"] }, description = "project depends only on the crates its sheet imports, under any binding." },
```

### outbound/language

```toml
{ alias = "crate-language", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-language"], params = { package = "idiomatic-sh-ryo-language", library = "ryo_language", binary = "absent", distribution = "absent" }, description = "The `language` crate (outbound): the contract every language implements, and the linked languages' port." },
{ alias = "nu-hex-language", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-language"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `language` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-language/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators"] }, description = "language depends only on the crates its sheet imports, under any binding." },
```

### outbound/store

```toml
{ alias = "crate-store", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-store"], params = { package = "idiomatic-sh-ryo-store", library = "ryo_store", binary = "absent", distribution = "absent" }, description = "The `store` crate (outbound): the tables of a run in memory." },
{ alias = "nu-hex-store", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-store"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `store` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-store/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-scheduler"] }, description = "store depends only on the crates its sheet imports, under any binding." },
```

### outbound/cache

```toml
{ alias = "crate-cache", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-cache"], params = { package = "idiomatic-sh-ryo-cache", library = "ryo_cache", binary = "absent", distribution = "absent" }, description = "The `cache` crate (outbound): what one run keeps for the next." },
{ alias = "nu-hex-cache", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-cache"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `cache` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-cache/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [] }, description = "cache depends only on the crates its sheet imports, under any binding." },
```

### outbound/corpus

```toml
{ alias = "crate-corpus", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-corpus"], params = { package = "idiomatic-sh-ryo-corpus", library = "ryo_corpus", binary = "absent", distribution = "absent" }, description = "The `corpus` crate (outbound): the files a request covers, and path globs." },
{ alias = "nu-hex-corpus", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-corpus"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `corpus` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-language"] }, description = "corpus depends only on the crates its sheet imports, under any binding." },
```

### outbound/scheduler

```toml
{ alias = "crate-scheduler", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-scheduler"], params = { package = "idiomatic-sh-ryo-scheduler", library = "ryo_scheduler", binary = "absent", distribution = "absent" }, description = "The `scheduler` crate (outbound): numbered jobs on a fixed number of workers." },
{ alias = "nu-hex-scheduler", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-scheduler"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `scheduler` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-scheduler/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [] }, description = "scheduler depends only on the crates its sheet imports, under any binding." },
```

### inbound/lint

```toml
{ alias = "crate-lint", spec = "idiomatic.arch/crate", include = ["crates/inbound/idiomatic-sh-ryo-lint"], params = { package = "idiomatic-sh-ryo-lint", library = "ryo_lint", binary = "absent", distribution = "absent" }, description = "The `lint` crate (inbound): lint requests in, one report or refusal per request out." },
{ alias = "nu-hex-lint", spec = "idiomatic.arch/nu-hex", include = ["crates/inbound/idiomatic-sh-ryo-lint"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `lint` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/inbound/idiomatic-sh-ryo-lint/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-project", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-scheduler"] }, description = "lint depends only on the crates its sheet imports, under any binding." },
{ spec = "idiomatic.arch/pipeline", include = ["crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint"], description = "Retained work preserves source freshness, bounded resource lifetimes and exact serial/parallel outcomes." },
```

### inbound/validate

```toml
{ alias = "crate-validate", spec = "idiomatic.arch/crate", include = ["crates/inbound/idiomatic-sh-ryo-validate"], params = { package = "idiomatic-sh-ryo-validate", library = "ryo_validate", binary = "absent", distribution = "absent" }, description = "The `validate` crate (inbound): is one RyoQL query valid, and what it uses." },
{ alias = "nu-hex-validate", spec = "idiomatic.arch/nu-hex", include = ["crates/inbound/idiomatic-sh-ryo-validate"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `validate` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-language"] }, description = "validate depends only on the crates its sheet imports, under any binding." },
```

### inbound/describe

```toml
{ alias = "crate-describe", spec = "idiomatic.arch/crate", include = ["crates/inbound/idiomatic-sh-ryo-describe"], params = { package = "idiomatic-sh-ryo-describe", library = "ryo_describe", binary = "absent", distribution = "absent" }, description = "The `describe` crate (inbound): the catalog described to a reader." },
{ alias = "nu-hex-describe", spec = "idiomatic.arch/nu-hex", include = ["crates/inbound/idiomatic-sh-ryo-describe"], params = { exposed = [], plugins = [], implements = [], item-trait = [] }, description = "The `describe` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/inbound/idiomatic-sh-ryo-describe/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-language"] }, description = "describe depends only on the crates its sheet imports, under any binding." },
```

### edges/sdk

```toml
{ alias = "crate-sdk", spec = "idiomatic.arch/crate", include = ["crates/edges/idiomatic-sh-ryo-sdk"], params = { package = "idiomatic-sh-ryo-sdk", library = "ryo", binary = "absent", distribution = "absent" }, description = "The `sdk` crate: package `idiomatic-sh-ryo-sdk`, library `ryo`." },
{ spec = "idiomatic.arch/sdk", include = ["crates/edges/idiomatic-sh-ryo-sdk"], count = { min = 0 }, params = { reexports = "REGENERATED from the drafted edges/sdk/api.txt `pub use` lines (list-matches-source compares them): one { resource, path, as } per line, e.g. { resource = \"linter\", path = \"ryo_lint::LintRequest\", as = \"LintRequest\" }, { resource = \"linter\", path = \"ryo_corpus::PathGlobsError\", as = \"PathGlobsError\" }" } },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/edges/idiomatic-sh-ryo-sdk/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-validate", "idiomatic-sh-ryo-describe", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-project", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-scheduler"] }, description = "The SDK takes the inbound crates it calls, the outbound crates its compositions build, and the domain and application crates whose vocabulary it re-exports (V88); never a language, a tool or the command line." },
{ template = "idiomatic.arch/public-api", file = "crates/edges/idiomatic-sh-ryo-sdk/api.txt", params = { library = "ryo" }, description = "The recorded public API of the SDK." },  # re-point of line 95
{ alias = "sdk-compile-fail", template = "idiomatic.arch/compile-fail", file = "crates/edges/idiomatic-sh-ryo-sdk/tests/compile_fail.rs" },  # re-point of lines 84-87
{ alias = "sdk-ui-case", template = "idiomatic.arch/ui-case", file = "crates/edges/idiomatic-sh-ryo-sdk/tests/ui/fail_{sdk_rejected}.rs", params = { case = "{sdk_rejected}" }, count = { min = 8 } },  # re-point of lines 84-87
{ alias = "sdk-ui-stderr", template = "idiomatic.arch/ui-stderr", file = "crates/edges/idiomatic-sh-ryo-sdk/tests/ui/fail_{sdk_rejected}.stderr", params = { case = "{sdk_rejected}" }, count = { min = 8 } },  # re-point of lines 84-87
{ alias = "sdk-ui-pass", template = "idiomatic.arch/ui-pass", file = "crates/edges/idiomatic-sh-ryo-sdk/tests/ui/pass_{sdk_accepted}.rs", params = { case = "{sdk_accepted}" } },  # re-point of lines 84-87
```

### edges/cli

```toml
{ alias = "cli-crate", spec = "idiomatic.arch/crate", include = ["crates/edges/idiomatic-sh-ryo"], params = { package = "idiomatic-sh-ryo", library = "ryo_cli", binary = "ryo", distribution = "shipped" }, description = "The product's command line crate, package `idiomatic-sh-ryo`, library `ryo_cli`, binary `ryo`." },  # re-point of line 114
{ spec = "idiomatic.arch/cli", include = ["crates/edges/idiomatic-sh-ryo"], params = { library = "ryo_cli", markdown = "offered", product = "ryo", writes = [] }, description = "The command line's shell in that crate." },  # re-point of line 115
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/edges/idiomatic-sh-ryo/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-validate", "idiomatic-sh-ryo-describe", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-project", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-css", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-typescript"] }, description = "The command line takes the crates its compositions build and the languages it links; never the SDK (edges-apart)." },  # re-point of line 18
{ template = "idiomatic.arch/build-script", file = "crates/edges/idiomatic-sh-ryo/build.rs", description = "The command line's build script: it writes `src/languages.rs` from the directories of `crates/languages/`." },  # re-point of line 78
```

### languages (nine crates)

```toml
{ spec = "idiomatic.ryo/language@0.5.0", include = ["crates/languages/idiomatic-sh-ryo-{lang}"], description = "Every language the directory holds is a language: its crate, its walk and project use cases (contracts of `ryo_language`), its file of kinds, a syntax adapter per parser library, a `linked` function, its fixtures and the allocation and conformance tests." },  # re-point of line 186, new spec version (section 4)
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/languages/*/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-language"] }, description = "A language depends on the language crate alone among the internal packages, never on the SDK or an engine crate, under any binding (V89)." },  # re-point of line 22
{ spec = "idiomatic.ryo/provider-imports", include = ["crates/languages/{lang}/src", "crates/languages/{lang}/tests", "crates/languages/{lang}/benchmarks/provider"], imports = { default = "deny", allow = ["benchmark::*", "ryo_*::fixtures::*", "ryo_language::*", "crate::*", "self::*", "super::*", "...the std entries of line 185, unchanged..."] } },  # re-point of line 185: `ryo::languages::*`, `ryo::link`, `ryo::reads`, `ryo::fills`, `ryo::linter::*`, `ryo::resources::languages::*` become `ryo_language::*` (V90)
{ rule = "idiomatic.arch/collection-members", include = ["crates/languages/*/src/**/collections.rs", "crates/languages/*/src/**/collections/**"], params = { item-trait = [{ collection = "relations", trait = "ryo_language::FillItem" }, { collection = "manifests", trait = "ryo_language::ManifestItem" }, { collection = "links", trait = "ryo_language::FillItem" }] } },  # re-point of line 59 (V91)
{ rule = "idiomatic.arch/item-contract", include = ["crates/languages/*/src/**/collections/**"] },  # re-point of line 61
{ rule = "idiomatic.arch/item-fixtures", include = ["crates/domain/idiomatic-sh-ryo-operators/**", "crates/languages/**"] },  # re-point of line 62 (core is gone; operator items live in operators)
{ rule = "idiomatic.ryo/absence-cites-the-standard", include = ["crates/languages/*/src/inbound/use_cases/*/use_case.rs"] },  # re-point of line 68
```

Each `crates/languages/<package>/tastemaker.toml` (nine, `closed = false`): `idiomatic.arch/no-library-types-at-boundary` `contracts = ["ryo_language::*"]` (was `["ryo::*"]`, V90); `source-import-allowlist` and `client-at-adapter` unchanged.

### benchmarks (tools/, the repository's top-level `tastemaker.toml`)

```toml
{ alias = "crate-benchmark", spec = "idiomatic.arch/crate", include = ["tools/benchmark"], params = { package = "idiomatic-sh-benchmark", library = "benchmark", binary = "benchmark-collector", distribution = "absent" } },  # moved from line 110
{ spec = "idiomatic.ryo/benchmark-collector", include = ["tools/benchmark"] },  # moved from line 111
{ alias = "nu-hex-benchmark", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark"], params = { exposed = [], plugins = [], implements = [], item-trait = [] } },  # moved from line 112
{ alias = "crate-benchmark-contracts", spec = "idiomatic.arch/crate", include = ["tools/benchmark_contracts"], params = { package = "idiomatic-sh-benchmark-contracts", library = "benchmark_contracts", binary = "absent", distribution = "absent" } },  # moved from line 190
{ alias = "nu-hex-benchmark-contracts", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark_contracts"], params = { exposed = [], plugins = [], implements = [], item-trait = [] } },  # moved from line 191
{ alias = "benchmark-doc-page", template = "idiomatic.arch/doc-page", file = "tools/benchmark/docs/{*page}", count = { min = 0 } },  # moved from line 102
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["tools/benchmark/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-benchmark-contracts", "idiomatic-sh-ryo-sdk"] } },  # moved from line 19 (values is gone)
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["tools/benchmark_contracts/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk"] } },  # moved from line 24
```

## 3. Existing entries re-pointed (the new line for each)

| trunk line | entry | new line |
|---|---|---|
| 12-15, 18, 20-21, 25-28 | the 14 internal-package and 5 local-dependency allowlists of the old crates | replaced by the per-crate allowlists of section 2 (one per crate, from its sheet's IMPORTS line); the local-dependency allowlists are folded in (one identity rule per manifest) |
| 16-17 | `library-surface` over the execution seam | retired: the seam crates (`execution`, `execution_domain`) are gone and every crate is named by its own listing; the SDK's surface is held by the `sdk` spec's `reexports` |
| 35 (crate-layers) | `layer-order` by manifest directory | `{ alias = "crate-layers", rule = "idiomatic.arch/layer-order", include = ["**/Cargo.toml"], exclude = ["crates/edges/idiomatic-sh-ryo/Cargo.toml", "**/tests/fixtures/**"], params = { layers = [["idiomatic-sh-ryo-sdk"], ["idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-validate", "idiomatic-sh-ryo-describe"], ["idiomatic-sh-ryo-project"], ["idiomatic-sh-ryo-execute"], ["idiomatic-sh-ryo-screen"], ["idiomatic-sh-ryo-css", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-typescript", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-cache"], ["idiomatic-sh-ryo-language", "idiomatic-sh-ryo-scheduler"], ["idiomatic-sh-ryo-programs"], ["idiomatic-sh-ryo-plan"], ["idiomatic-sh-ryo-ryoql"], ["idiomatic-sh-ryo-operators"], ["idiomatic-sh-ryo-relations"], ["idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-tree"], ["idiomatic-sh-ryo-table"]] } },` |
| 36 (edges-apart) | the command line above the SDK | `{ alias = "edges-apart", rule = "idiomatic.arch/layer-order", include = ["crates/edges/idiomatic-sh-ryo/Cargo.toml"], params = { layers = [["idiomatic-sh-ryo-sdk"], ["idiomatic-sh-ryo"]] } },` |
| 37 (distribution-wiring) | the command line's distribution wiring | include re-pointed from `cli/**` to `crates/edges/idiomatic-sh-ryo/**` |
| 42 | `no-default-trait-methods` | `{ rule = "idiomatic.arch/no-default-trait-methods", include = ["crates/outbound/idiomatic-sh-ryo-language/src/**/*.rs", "crates/domain/idiomatic-sh-ryo-relations/src/**/*.rs", "crates/domain/idiomatic-sh-ryo-table/src/**/*.rs", "crates/domain/idiomatic-sh-ryo-tree/src/**/*.rs", "crates/edges/idiomatic-sh-ryo-sdk/src/resources/languages.rs", "crates/edges/idiomatic-sh-ryo-sdk/src/resources/languages/**/*.rs"] },` (extended to table and tree, whose traits the store and the tree implement) |
| 43 | `no-negated-feature-cfg` | include `["crates/*/*/src/**/*.rs", "tools/*/src/**/*.rs"]` |
| 45 | `no-language-names` | include `["crates/**"]`, exclude adds `"crates/languages/**"` and replaces `"cli/src/languages.rs"` by `"crates/edges/idiomatic-sh-ryo/src/languages.rs"` (V92); params unchanged |
| 59, 61, 62, 68 | language collections, item contract, item fixtures, absence citation | section 2, languages |
| 69 | `operator-meaning-once` | section 2, operators |
| 70 | `fact-reads-through-lookup` | `{ rule = "idiomatic.ryo/fact-reads-through-lookup", include = ["crates/domain/idiomatic-sh-ryo-plan/src/**", "crates/application/idiomatic-sh-ryo-execute/src/**"], exclude = ["**/*_test.rs", "**/*_test/**", "**/fixtures.rs", "**/fixtures/**"], params = { forbidden = ['*Relation::*'] } },` |
| 71 | `entry-traits-witnessed` over execution's interfaces | `{ rule = "idiomatic.arch/entry-traits-witnessed", include = ["crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint/interface.rs", "crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint/fixtures/contract.rs"], params = { interfaces = ["crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint/interface.rs"] } },` (the SDK-facing contract the SDK's tests witness) |
| 72 | `catalog-lists-every-item` | section 2, relations |
| 73 | `grammar-lists-every-parser` | include and `parsers` re-pointed to `crates/domain/idiomatic-sh-ryo-ryoql/src/outbound/syntax/adapters/winnow/{adapter,constants}.rs` and `crates/domain/idiomatic-sh-ryo-relations/src/domain/relations/constants.rs` (values' constants are gone) |
| 74 | `relation-columns-by-name` | include `["crates/domain/idiomatic-sh-ryo-plan/src/**", "crates/domain/idiomatic-sh-ryo-ryoql/src/**", "crates/inbound/idiomatic-sh-ryo-lint/src/**"]` |
| 78-83 | templates under `cli/` and `crates/language/tests/` | `crates/edges/idiomatic-sh-ryo/build.rs`; `crates/outbound/idiomatic-sh-ryo-language/tests/{compile_fail.rs, ui/fail_{rejected}.rs, ui/fail_{rejected}.stderr, ui/pass_{accepted}.rs, allocation.rs}` |
| 84-87, 95 | the SDK's templates | section 2, edges/sdk |
| 88 | `lint-allocation-test` | `file = "crates/inbound/idiomatic-sh-ryo-lint/tests/allocation.rs"` |
| 102, 110-112, 190-191 | the benchmark entries | section 2, benchmarks (moved to the top-level manifest) |
| 105-109, 116-123, 178-183, 107-108 (execution) | `crate-*`/`nu-hex-*` of the old crates | replaced by section 2: core -> lint (and the application crates), executor/execution/execution_domain -> execute, screen, project, programs, operators; query_language -> ryoql, plan; values -> the crates that own each word; language, relations, sdk kept and re-pointed |
| 113 | `pipeline` at core's lint use case | section 2, lint |
| 114-115 | `cli-crate`, `cli` | section 2, edges/cli |
| 124 | `sdk` spec | section 2, edges/sdk (`reexports` regenerated) |
| 125 | `idiomatic-rust` | `{ spec = "idiomatic.arch/idiomatic-rust", include = ["."], params = { internal-crates = [], test-contracts = [...the 35 SDK paths of line 125, with `ryo::linter::WorkerPool::from` kept, `ryo::linter::Glob::try_from` kept...], apart = "crates/languages", allowed-paths = ["**/*_test.rs", "**/src/inbound/use_cases/*/acceptance.rs", "**/tests/**", "**/benches/**", "**/benchmarks/provider/**", "**/test.rs"], heap-accounting-owners = [], libraries = ["winnow::*", "blake3::*", "sysinfo::*", "rayon::*", "postcard::*"] } },` Owner, 28 Nov ("no public contracts have plain types"): `allowed-paths` drops `**/constants.rs`, `**/errors.rs`, `**/schemas.rs`, `cli/src/**`, `cli/build.rs`, `**/fixtures/**`, `**/fixtures.rs`; `internal-crates` is empty, so `no-sync-in-public-api`, `no-public-options` and `no-reexports` read every crate's public items (the drafts obey them now) |
| 185, 186 | provider imports, the language spec | section 2, languages |

## 4. New versions of shared definitions the new tree needs (never edits)

| definition | why | the new version |
|---|---|---|
| `idiomatic.ryo/language` 0.4.18 -> 0.5.0 | hard-codes `ryo::languages::Parse`/`Project`, contracts at `src/inbound/contracts/{parse,project}`, the SDK as a language's one dependency (V89, V91) | contracts at `src/inbound/use_cases/{walk,project}` implementing `ryo_language::inbound::use_cases::walk::interface::WalkUseCase` and `...::project::interface::ProjectUseCase`; `language-depends-on-ryo-only` names `idiomatic-sh-ryo-language`; `semantics-in-parse` reads the walk; item traits `ryo_language::FillItem`, `ryo_language::ManifestItem` |
| `idiomatic.ryo/contract` 0.7.1 -> 0.8.0 | the contract trait paths (V91) | `trait` params `ryo_language::inbound::use_cases::{walk,project}::interface::*UseCase`; `contract-implements` over the same |
| 7 shared rows that hard-code `cli/` or `languages/**` (`io-at-boundary`, `no-temp-in-use-cases`, `repeated-string-literals`, `pub-item-unreferenced-elsewhere` x2, `one-type-per-name`, `readme-blocks-executed`) | the command line and the languages move under `crates/` (tm-rules.md summary 10) | new versions of `idiomatic-rust` (0.1.17) and `idiomatic-project` (0.3.6) whose excludes name `{cli}` and `{apart}` params, set here to `crates/edges/idiomatic-sh-ryo` and `crates/languages` |
| `no-public-options` 0.2.0 -> 0.3.0 (in `idiomatic-rust` 0.1.17) | owner: no `Option` anywhere public; the rule reads only public fields and excludes `dtos.rs`, `schemas.rs` | reads public fields, parameters and returns, with no file excluded |
| `use-case/use-case-ports` 0.1.3 -> 0.2.0 (PENDING owner decisions execute 7 and lint 7) | a use case generic over another use case whose methods are generic over the store keeps the per-cell reads static (perf row 39; table spike +0.7% for a `dyn`) | admits a struct type parameter bounded by a use-case trait whose methods are generic over a `TablePort` type; every other field stays `Arc<dyn <Name>Port>` |
| `idiomatic.arch/nu-hex` placement for the eight logic-only crates (PENDING) | owner, 28 Nov: a tiny set of design primitives for logic-only crates | a separate pass names the spec; until then those crates carry only `crate-<name>` and their allowlist |

