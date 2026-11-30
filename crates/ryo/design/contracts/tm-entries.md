# Tastemaker entries for the new tree (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

The exact lines of `crates/ryo/tastemaker.toml` (paths relative to `crates/ryo/`) that the 23 drafted crates need, and every existing entry that must be re-pointed or needs a new version of a shared definition. Folders follow PLAN section 4: `crates/{domain,application,outbound,languages,inbound,edges}/<package>`; the tools move to the repository's top-level `tools/` and its manifest. Written from tm-rules.md (trunk 2a207464c) and the sheets' IMPORTS lines; nothing was run.

Owner, 28 Nov: the eight logic-only crates (table, tree, symbols, relations, operators, ryoql, plan, programs) get their `crate-<name>` entry and their package allowlist now; their `nu-hex-<name>` entries are PENDING ("for the logic only crates we need to have a tiny set of design primitives"): a separate pass names the primitive set and the spec that places it. The other 15 get both. (DOMAIN 28 Nov, bead .107: done; the eight place `idiomatic.arch/domain@0.1.0`, section 5, and the 15 move to `idiomatic.arch/nu-hex` 0.4.0 in the same landing, section 5b.)
ASSETS 29 Nov (bead ryo-fmx3.1.13.23.4.127): every new definition of sections 4 (the path params), 5, 5d and 6 is now a real Tastemaker asset, proven by build 139's `tm validate` and run over the stub workspace, at `tm-assets/` (section 7 lists them, the proofs and every change to this draft they forced; the entries below carry the changes, marked `ASSETS 29 Nov`).
Bead .107 (28 Nov): the pending entries are now `domain-<name>`, placing the new shared spec `idiomatic.arch/domain@0.1.0` (owner: "domain we can call "domain" spec?" / "ok domain works"), drafted in section 5; the pattern is `PATTERN.md`, the concepts of each crate `domain-interfaces.md`.

## 1. Workspace and variables (re-point lines 8 and 9)

```toml
variables = { domain-libraries = ["ryo_measure", "ryo_table", "ryo_tree", "ryo_symbols", "ryo_relations", "ryo_operators", "ryo_ryoql", "ryo_plan", "ryo_programs"], internal-packages = ["idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts", "idiomatic-sh-ryo", "idiomatic-sh-ryo-measure", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-css", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-cross_file", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-python-ruff-benchmark", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-rust-clippy-benchmark", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-typescript", "idiomatic-sh-ryo-validate"], domain-packages = ["idiomatic-sh-ryo-measure", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs"] }
workspace = { name = "ryo", members = ["crates/domain/*", "crates/application/*", "crates/outbound/*", "crates/inbound/*", "crates/edges/*", "crates/languages/*"], rules-exclude = ["crates/languages/*/tests/fixtures/relations/*/input.*", "**/tests/fixtures/suite/**/*.*", "**/tests/fixtures/standard/**/*.*", "**/tests/fixtures/corpus/**/*.*", "crates/languages/idiomatic-sh-ryo-go/tests/fixtures/manifests/workspace/skip/**", "crates/languages/*/tests/fixtures/manifests/invalid-*/**"], dependencies = [{ package = "idiomatic.arch", path = "../../tastemaker" }, { package = "idiomatic.ryo", path = "tastemaker" }] }
```

[changed: RECHECK-SHARED 29 Nov: `domain-packages` gains `idiomatic-sh-ryo-measure`, as `domain-libraries` and `internal-packages` already name it: the `domain` spec's dependency rule reads `domain-packages`, and every domain crate names measure (in IMPORTS or as a dev-dependency)]

Was: line 8 listed `idiomatic-sh-ryo-core`, `-execution`, `-execution-domain`, `-executor`, `-matching`, `-query_language`, `-values` (gone) and none of the 17 new packages; line 9 named `crates/execution`, `crates/execution_domain`, `crates/sdk`, `languages/*`.

## 2. One entry set per crate (23)

### domain/table

```toml
{ alias = "crate-table", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-table"], params = { package = "idiomatic-sh-ryo-table", library = "ryo_table", binary = "absent", distribution = "absent" }, description = "The `table` crate (domain): what a table is, in logical words: columns, kinds, rows, cells, and the store contract." },
{ alias = "domain-table", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-table"], params = { contracts = ["tables", "store_factory"], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `table` crate inside: two contract concepts, `tables/` (the store implements `Tables`) and `store_factory/` (the store implements `StoreFactory`); each an interface and its contract cases `fixtures/contract.rs`, no service (domain-interfaces.md section 1)." },  # [changed: ASSETS 29 Nov (bead ryo-fmx3.1.13.23.4.127): `store_factory` added to `contracts`: the stub store implements `ryo_table::StoreFactory` and the table stub has no `service.rs` for it, so the domain spec asked for one; `internal-packages` added to every `domain-*` entry, the domain spec's fourth param (section 7)]
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-table/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-measure"] }, description = "table depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### domain/tree

```toml
{ alias = "crate-tree", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-tree"], params = { package = "idiomatic-sh-ryo-tree", library = "ryo_tree", binary = "absent", distribution = "absent" }, description = "The `tree` crate (domain): the syntax tree of one file and its one-pass writer." },
{ alias = "domain-tree", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-tree"], params = { contracts = [], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `tree` crate inside: three concepts, `tree_read/`, `tree_write/` and `locate/`; each concept an interface and its service (domain-interfaces.md section 2)." },  # [changed: RECHECK-SHARED 29 Nov: D4: five concepts now, `tree_read/`, `tree_text/` (`TreeRead`'s supertrait), `tree_write/`, `locate/` and the crate-private `numbering/` (as relations' `form/`), so no file needs a file-length ignore; the description's "three concepts" is read as these five]
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-tree/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"] }, description = "tree depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### domain/symbols

```toml
{ alias = "crate-symbols", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-symbols"], params = { package = "idiomatic-sh-ryo-symbols", library = "ryo_symbols", binary = "absent", distribution = "absent" }, description = "The `symbols` crate (domain): the run's dictionary: text to one dense number and back." },
{ alias = "domain-symbols", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-symbols"], params = { contracts = [], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `symbols` crate inside: two concepts, `lookup/` and `intern/`; each concept an interface and its service (domain-interfaces.md section 3)." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-symbols/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-measure"] }, description = "symbols depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### domain/relations

```toml
{ alias = "crate-relations", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-relations"], params = { package = "idiomatic-sh-ryo-relations", library = "ryo_relations", binary = "absent", distribution = "absent" }, description = "The `relations` crate (domain): the catalog of relations, their columns and the typed cells." },
{ alias = "domain-relations", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-relations"], params = { contracts = ["row_writer"], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `relations` crate inside: `catalog/` (with the relations collection), `description/` (its types in `description/types.rs`), `terms/`, `cells/`, the contract `row_writer/` and the crate-private `form/` (the `relation_row!` expansion); each concept an interface and its service (domain-interfaces.md section 4)." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-relations/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-measure"] }, description = "relations depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
{ rule = "idiomatic.arch/catalog-lists-every-item", include = ["crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations.rs", "crates/domain/idiomatic-sh-ryo-relations/src/catalog/service.rs"], params = { collection = ["crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations.rs"], catalog = ["crates/domain/idiomatic-sh-ryo-relations/src/catalog/service.rs"], except = ["interface"] } },  # re-point of line 72 (the domain pattern: the collection under the catalog concept)
```

### domain/operators

```toml
{ alias = "crate-operators", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-operators"], params = { package = "idiomatic-sh-ryo-operators", library = "ryo_operators", binary = "absent", distribution = "absent" }, description = "The `operators` crate (domain): what every query operator means, preparing and running a plan's steps." },
{ alias = "domain-operators", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-operators"], params = { contracts = [], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `operators` crate inside: `prepare/`, `run/`, `operator_catalog/` (with the operators collection), `compare/` (with the functions collection); each concept an interface and its service (domain-interfaces.md section 5)." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-operators/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-measure"] }, description = "operators depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
{ rule = "idiomatic.arch/operator-meaning-once", include = ["crates/domain/idiomatic-sh-ryo-operators/src/**"], exclude = ["**/*_test.rs", "**/fixtures.rs", "**/fixtures/**", "**/acceptance.rs"], params = { calls = ["{OperatorCall,*::OperatorCall}::*"] } },  # re-point of line 69 (engine-calls as at the tip)
```

### domain/ryoql

```toml
{ alias = "crate-ryoql", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-ryoql"], params = { package = "idiomatic-sh-ryo-ryoql", library = "ryo_ryoql", binary = "absent", distribution = "absent" }, description = "The `ryoql` crate (domain): RyoQL: query text to a checked program or a located refusal." },
{ alias = "domain-ryoql", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-ryoql"], params = { contracts = [], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `ryoql` crate inside: `syntax/`, `parse/`, `check/`, `describe/`; each concept an interface and its service (domain-interfaces.md section 6)." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-ryoql/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-measure"] }, description = "ryoql depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### domain/plan

```toml
{ alias = "crate-plan", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-plan"], params = { package = "idiomatic-sh-ryo-plan", library = "ryo_plan", binary = "absent", distribution = "absent" }, description = "The `plan` crate (domain): one plan of shared steps per request, its cut and its crossings." },
{ alias = "domain-plan", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-plan"], params = { contracts = [], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `plan` crate inside: `lower/` and five crate-private concepts (`expansion/`, `typing/`, `passes/`, `kind_check/`, `partition/`); each concept an interface and its service (domain-interfaces.md section 7)." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-plan/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-measure"] }, description = "plan depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### domain/programs

```toml
{ alias = "crate-programs", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-programs"], params = { package = "idiomatic-sh-ryo-programs", library = "ryo_programs", binary = "absent", distribution = "absent" }, description = "The `programs` crate (domain): a lint call's rules loaded once (each rule's own lowered plan, its cut and emit), then bound per worker at execute's `open` (`Bind`, M8)." },
{ alias = "domain-programs", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-programs"], params = { contracts = [], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `programs` crate inside: two concepts, `load/` and `bind/` (`BindEnv` beside `BindService` in `bind/service.rs`); each concept an interface and its service (domain-interfaces.md section 8)." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-programs/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-measure"] }, description = "programs depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### application/screen

```toml
{ alias = "crate-screen", spec = "idiomatic.arch/crate", include = ["crates/application/idiomatic-sh-ryo-screen"], params = { package = "idiomatic-sh-ryo-screen", library = "ryo_screen", binary = "absent", distribution = "absent" }, description = "The `screen` crate (application): per file, which rules can find anything." },
{ alias = "nu-hex-screen", spec = "idiomatic.arch/nu-hex", include = ["crates/application/idiomatic-sh-ryo-screen"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `screen` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/application/idiomatic-sh-ryo-screen/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-measure"] }, description = "screen depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### application/execute

```toml
{ alias = "crate-execute", spec = "idiomatic.arch/crate", include = ["crates/application/idiomatic-sh-ryo-execute"], params = { package = "idiomatic-sh-ryo-execute", library = "ryo_execute", binary = "absent", distribution = "absent" }, description = "The `execute` crate (application): one file's rules run, its findings handed back." },
{ alias = "nu-hex-execute", spec = "idiomatic.arch/nu-hex", include = ["crates/application/idiomatic-sh-ryo-execute"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `execute` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/application/idiomatic-sh-ryo-execute/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-measure"] }, description = "execute depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### application/project

```toml
{ alias = "crate-cross_file", spec = "idiomatic.arch/crate", include = ["crates/application/idiomatic-sh-ryo-cross_file"], params = { package = "idiomatic-sh-ryo-cross_file", library = "ryo_cross_file", binary = "absent", distribution = "absent" }, description = "The `cross_file` crate (application): the rules that look across files." },
{ alias = "nu-hex-cross_file", spec = "idiomatic.arch/nu-hex", include = ["crates/application/idiomatic-sh-ryo-cross_file"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `cross_file` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/application/idiomatic-sh-ryo-cross_file/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-measure"] }, description = "cross_file depends only on the crates its sheet imports, under any binding." },  # [changed: CONSIST 28 Nov: tree added, for `ryo_tree::Locate` and the one `Place` (item e)]  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### outbound/language

```toml
{ alias = "crate-language", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-language"], params = { package = "idiomatic-sh-ryo-language", library = "ryo_language", binary = "absent", distribution = "absent" }, description = "The `language` crate (outbound): the contract every language implements, and the linked languages' port." },
{ alias = "nu-hex-language", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-language"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `language` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-language/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-measure"] }, description = "language depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### outbound/store

```toml
{ alias = "crate-store", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-store"], params = { package = "idiomatic-sh-ryo-store", library = "ryo_store", binary = "absent", distribution = "absent" }, description = "The `store` crate (outbound): the tables of a run in memory." },
{ alias = "nu-hex-store", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-store"], params = { exposed = [], plugins = [], implements = [], concept-implements = [{ concept = "tables", crate = "ryo_table", interface = "Tables" }], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `store` crate inside: its use cases, domain concepts, ports with their adapters beside them; its `tables/` concept implements `ryo_table::Tables` (STUB 28 Nov, bead .110: the param is 0.4.0's table form, 5b; proved by the stub workspace, stub-compile.md)." },  # [changed: ASSETS 29 Nov (bead ryo-fmx3.1.13.23.4.127): the concept row moves to nu-hex 0.4.0's own `concept-implements`; RyoQL's `rows` refuses one `list<table>` whose rows have different keys, and `implements` keeps the use-case rows (section 7)]
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-store/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"] }, description = "store depends only on the crates its sheet imports, under any binding." },  # [changed: CONSIST 28 Nov (bead .111 item l): scheduler removed; the store sheet's IMPORTS is table alone (DI 28 Nov: the per-worker store comes from the injected StoreFactory, not the scheduler)]  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### outbound/cache

```toml
{ alias = "crate-cache", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-cache"], params = { package = "idiomatic-sh-ryo-cache", library = "ryo_cache", binary = "absent", distribution = "absent" }, description = "The `cache` crate (outbound): what one run keeps for the next." },
{ alias = "nu-hex-cache", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-cache"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `cache` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-cache/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-measure"] }, description = "cache depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### outbound/corpus

```toml
{ alias = "crate-corpus", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-corpus"], params = { package = "idiomatic-sh-ryo-corpus", library = "ryo_corpus", binary = "absent", distribution = "absent" }, description = "The `corpus` crate (outbound): the files a request covers." },
{ alias = "nu-hex-corpus", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-corpus"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `corpus` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-language", "idiomatic-sh-ryo-measure"] }, description = "corpus depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### outbound/scheduler

```toml
{ alias = "crate-scheduler", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-scheduler"], params = { package = "idiomatic-sh-ryo-scheduler", library = "ryo_scheduler", binary = "absent", distribution = "absent" }, description = "The `scheduler` crate (outbound): numbered jobs on a fixed number of workers." },
{ alias = "nu-hex-scheduler", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-scheduler"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `scheduler` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-scheduler/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-measure"] }, description = "scheduler depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### inbound/lint

```toml
{ alias = "crate-lint", spec = "idiomatic.arch/crate", include = ["crates/inbound/idiomatic-sh-ryo-lint"], params = { package = "idiomatic-sh-ryo-lint", library = "ryo_lint", binary = "absent", distribution = "absent" }, description = "The `lint` crate (inbound): lint requests in, one report or refusal per request out." },
{ alias = "nu-hex-lint", spec = "idiomatic.arch/nu-hex", include = ["crates/inbound/idiomatic-sh-ryo-lint"], params = { exposed = [], plugins = ["path_globs"], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `lint` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/inbound/idiomatic-sh-ryo-lint/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-cross_file", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-measure"] }, description = "lint depends only on the crates its sheet imports, under any binding." },  # [changed: CONSIST 28 Nov: tree added, for `ryo_tree::Locate` and the one `Place` (item e)]  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
{ spec = "idiomatic.arch/pipeline", include = ["crates/inbound/idiomatic-sh-ryo-lint/src/inbound/use_cases/lint"], description = "Retained work preserves source freshness, bounded resource lifetimes and exact serial/parallel outcomes." },
```

### inbound/validate

```toml
{ alias = "crate-validate", spec = "idiomatic.arch/crate", include = ["crates/inbound/idiomatic-sh-ryo-validate"], params = { package = "idiomatic-sh-ryo-validate", library = "ryo_validate", binary = "absent", distribution = "absent" }, description = "The `validate` crate (inbound): is one RyoQL query valid, and what it uses." },
{ alias = "nu-hex-validate", spec = "idiomatic.arch/nu-hex", include = ["crates/inbound/idiomatic-sh-ryo-validate"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `validate` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-measure"] }, description = "validate depends only on the crates its sheet imports, under any binding." },  # [changed: RECHECK-SHARED 29 Nov: measure added (E2): the crate takes the kit, or names `ryo_measure` as a dev-dependency (`CountingAllocator`, `RecordingKit`), and this rule reads every binding]
```

### inbound/describe

DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): the crate is not built, so none of the three lines below
is added: `crate-describe`, `nu-hex-describe` and its package allowlist go; `idiomatic-sh-ryo-describe` leaves the
`internal-packages` variable (section 1) and the SDK's and the command line's allowlists. Kept here as the record.

```toml
{ alias = "crate-describe", spec = "idiomatic.arch/crate", include = ["crates/inbound/idiomatic-sh-ryo-describe"], params = { package = "idiomatic-sh-ryo-describe", library = "ryo_describe", binary = "absent", distribution = "absent" }, description = "The `describe` crate (inbound): the catalog described to a reader." },
{ alias = "nu-hex-describe", spec = "idiomatic.arch/nu-hex", include = ["crates/inbound/idiomatic-sh-ryo-describe"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `describe` crate inside: its use cases, domain concepts, ports with their adapters beside them." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/inbound/idiomatic-sh-ryo-describe/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-language"] }, description = "describe depends only on the crates its sheet imports, under any binding." },
```

### edges/sdk

```toml
{ alias = "crate-sdk", spec = "idiomatic.arch/crate", include = ["crates/edges/idiomatic-sh-ryo-sdk"], params = { package = "idiomatic-sh-ryo-sdk", library = "ryo", binary = "absent", distribution = "absent" }, description = "The `sdk` crate: package `idiomatic-sh-ryo-sdk`, library `ryo`." },
{ spec = "idiomatic.arch/sdk", include = ["crates/edges/idiomatic-sh-ryo-sdk"], count = { min = 0 }, params = { reexports = "REGENERATED from the drafted edges/sdk/api.txt `pub use` lines (list-matches-source compares them): one { resource, path, as } per line, e.g. { resource = \"linter\", path = \"ryo_lint::LintRequest\", as = \"LintRequest\" }, { resource = \"linter\", path = \"ryo_lint::PathGlobsError\", as = \"PathGlobsError\" }" } },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/edges/idiomatic-sh-ryo-sdk/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-validate", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-cross_file", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-measure"] }, description = "The SDK takes the inbound crates it calls, the outbound crates its compositions build, and the domain and application crates whose vocabulary it re-exports (V88); never a language, a tool or the command line." },  # [changed: RECHECK-SHARED 29 Nov: tree (`LocateService`, composed into execute and cross-file; RECONCILE 29 Nov) and measure (the edge composes `GateKit`; PROFILING 29 Nov) added (E2)]
{ template = "idiomatic.arch/public-api", file = "crates/edges/idiomatic-sh-ryo-sdk/api.txt", params = { library = "ryo" }, description = "The recorded public API of the SDK." },  # re-point of line 95
# [changed: CONSIST 28 Nov (bead .111 item f): the four `sdk-compile-fail`, `sdk-ui-case`, `sdk-ui-stderr`, `sdk-ui-pass` entries (re-points of lines 84-87) are retired: the SDK's trybuild runner and its 14 cases move to outbound/language with the macros (language sheet section 6, sdk sheet section 6), where the language's own compile-fail, ui-case, ui-stderr and ui-pass templates (line 242 re-points) place them; the edges/sdk crate has no tests/ui]
```

### edges/cli

```toml
{ alias = "crate-cli", spec = "idiomatic.arch/crate", include = ["crates/edges/idiomatic-sh-ryo"], params = { package = "idiomatic-sh-ryo", library = "ryo_cli", binary = "ryo", distribution = "shipped" }, description = "The product's command line crate, package `idiomatic-sh-ryo`, library `ryo_cli`, binary `ryo`." },  # re-point of line 114
{ spec = "idiomatic.arch/cli@0.14.0", include = ["crates/edges/idiomatic-sh-ryo"], params = { library = "ryo_cli", markdown = "offered", product = "ryo", writes = [], probe = "`query run` of a comment query over one `smoke.rs`", languages = "linked" }, description = "The command line's shell in that crate." },  # re-point of line 115; PICKS 29 Nov, pick 10: at 0.14.0 (cli decision 9), locked by Ryo's tastemaker.lock alone
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/edges/idiomatic-sh-ryo/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-validate", "idiomatic-sh-ryo-language", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-cache", "idiomatic-sh-ryo-scheduler", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-programs", "idiomatic-sh-ryo-ryoql", "idiomatic-sh-ryo-plan", "idiomatic-sh-ryo-operators", "idiomatic-sh-ryo-screen", "idiomatic-sh-ryo-execute", "idiomatic-sh-ryo-cross_file", "idiomatic-sh-ryo-relations", "idiomatic-sh-ryo-table", "idiomatic-sh-ryo-css", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-typescript", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-measure", "idiomatic-sh-ryo-profile"] }, description = "The command line takes the crates its compositions build and the languages it links; never the SDK (edges-apart)." },  # re-point of line 18  # [changed: RECHECK-SHARED 29 Nov: tree (`LocateService`, composed into execute and cross-file; RECONCILE 29 Nov) and measure (the edge composes `GateKit`; PROFILING 29 Nov) added (E2)]  # [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": + idiomatic-sh-ryo-profile, an optional dependency behind the feature `profile` only, off by default (G6)] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: idiomatic-sh-ryo-profile stays allowed for the package, as a normal dependency used only by the `ryo-profile` binary (no `profile` feature); `instruments-composed-at-edge` checks the `ryo` binary's sources (src/main.rs, src/lib.rs) never name it
{ template = "idiomatic.arch/build-script", file = "crates/edges/idiomatic-sh-ryo/build.rs", description = "The command line's build script: it writes `src/languages.rs` from the directories of `crates/languages/`." },  # re-point of line 78
```

### languages (nine crates)

```toml
{ spec = "idiomatic.ryo/language@0.5.0", include = ["crates/languages/idiomatic-sh-ryo-{lang}"], description = "Every language the directory holds is a language: its crate, its walk and project use cases (contracts of `ryo_language`), its file of kinds, a syntax adapter per parser library, a `linked` function, its fixtures and the allocation and conformance tests." },  # re-point of line 186, new spec version (section 4)
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/languages/*/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-language"] }, description = "A language depends on the language crate alone among the internal packages, never on the SDK or an engine crate, under any binding (V89)." },  # re-point of line 22  # [changed: RECHECK-SHARED 29 Nov: unchanged: a language names no measure under any binding; the kit, `CountingAllocator`, `RecordingCounts`, `RecordingKit` and `reports_every_point` are `ryo_language`'s re-exports (N57), so `language-depends-on-ryo-only` 0.3.0 holds as it is]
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
{ alias = "nu-hex-benchmark", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = [] } },  # moved from line 112
{ alias = "crate-benchmark-contracts", spec = "idiomatic.arch/crate", include = ["tools/benchmark_contracts"], params = { package = "idiomatic-sh-benchmark-contracts", library = "benchmark_contracts", binary = "absent", distribution = "absent" } },  # moved from line 190
{ alias = "nu-hex-benchmark-contracts", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark_contracts"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = [] } },  # moved from line 191
{ alias = "benchmark-doc-page", template = "idiomatic.arch/doc-page", file = "tools/benchmark/docs/{*page}", count = { min = 0 } },  # moved from line 102
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["tools/benchmark/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-benchmark-contracts", "idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-css", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-typescript"] } },  # moved from line 19 (values is gone)
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["tools/benchmark_contracts/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk"] } },  # moved from line 24
```

## 3. Existing entries re-pointed (the new line for each)

| trunk line | entry | new line |
|---|---|---|
| 12-15, 18, 20-21, 25-28 | the 14 internal-package and 5 local-dependency allowlists of the old crates | replaced by the per-crate allowlists of section 2 (one per crate, from its sheet's IMPORTS line); the local-dependency allowlists are folded in (one identity rule per manifest) |
| 16-17 | `library-surface` over the execution seam | retired: the seam crates (`execution`, `execution_domain`) are gone and every crate is named by its own listing; the SDK's surface is held by the `sdk` spec's `reexports` |
| 35 (crate-layers) | `layer-order` by manifest directory | `{ alias = "crate-layers", rule = "idiomatic.arch/layer-order", include = ["**/Cargo.toml"], exclude = ["crates/edges/idiomatic-sh-ryo/Cargo.toml", "**/tests/fixtures/**"], params = { layers = [["idiomatic-sh-ryo-sdk"], ["idiomatic-sh-ryo-lint", "idiomatic-sh-ryo-validate", "idiomatic-sh-ryo-describe"], ["idiomatic-sh-ryo-cross_file"], ["idiomatic-sh-ryo-execute"], ["idiomatic-sh-ryo-screen"], ["idiomatic-sh-ryo-css", "idiomatic-sh-ryo-go", "idiomatic-sh-ryo-html", "idiomatic-sh-ryo-json", "idiomatic-sh-ryo-markdown", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-toml", "idiomatic-sh-ryo-typescript", "idiomatic-sh-ryo-corpus", "idiomatic-sh-ryo-store", "idiomatic-sh-ryo-cache"], ["idiomatic-sh-ryo-language", "idiomatic-sh-ryo-scheduler"], ["idiomatic-sh-ryo-programs"], ["idiomatic-sh-ryo-plan"], ["idiomatic-sh-ryo-ryoql"], ["idiomatic-sh-ryo-operators"], ["idiomatic-sh-ryo-relations"], ["idiomatic-sh-ryo-symbols", "idiomatic-sh-ryo-tree"], ["idiomatic-sh-ryo-table"]] } },` |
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
| 73 | `grammar-lists-every-parser` | bead .107 (the domain pattern): `parsers = ["crates/domain/idiomatic-sh-ryo-ryoql/src/syntax/service.rs", "crates/domain/idiomatic-sh-ryo-ryoql/src/program_text/service.rs", "crates/domain/idiomatic-sh-ryo-ryoql/src/program_line/service.rs", "crates/domain/idiomatic-sh-ryo-ryoql/src/conditions/service.rs"]` (PICKS 29 Nov, pick 2: the parser split into three crate-private concepts), `grammar = ["crates/domain/idiomatic-sh-ryo-ryoql/src/syntax/constants.rs"]`, and the relations words at `crates/domain/idiomatic-sh-ryo-relations/src/catalog/constants.rs`; include = those three files (values' constants are gone) |
| 74 | `relation-columns-by-name` | include `["crates/domain/idiomatic-sh-ryo-plan/src/**", "crates/domain/idiomatic-sh-ryo-ryoql/src/**", "crates/inbound/idiomatic-sh-ryo-lint/src/**"]` |
| 78-83 | templates under `cli/` and `crates/language/tests/` | `crates/edges/idiomatic-sh-ryo/build.rs`; `crates/outbound/idiomatic-sh-ryo-language/tests/{compile_fail.rs, ui/fail_{rejected}.rs, ui/fail_{rejected}.stderr, ui/pass_{accepted}.rs, allocation.rs}` |
| 84-87, 95 | the SDK's templates | 95 (public-api): section 2, edges/sdk; 84-87 (the SDK's compile cases): retired, the cases move to outbound/language and its line-242 templates cover them [changed: CONSIST 28 Nov: was section 2, edges/sdk, against the sdk and language sheets section 6] |
| 88 | `lint-allocation-test` | `file = "crates/inbound/idiomatic-sh-ryo-lint/tests/allocation.rs"` |
| 102, 110-112, 190-191 | the benchmark entries | section 2, benchmarks (moved to the top-level manifest) |
| 105-109, 116-123, 178-183, 107-108 (execution) | `crate-*`/`nu-hex-*` of the old crates | replaced by section 2: core -> lint (and the application crates), executor/execution/execution_domain -> execute, screen, project, programs, operators; query_language -> ryoql, plan; values -> the crates that own each word; language, relations, sdk kept and re-pointed |
| 113 | `pipeline` at core's lint use case | section 2, lint |
| 114-115 | `cli-crate`, `cli` | section 2, edges/cli |
| 124 | `sdk` spec | section 2, edges/sdk (`reexports` regenerated) |
| 125 | `idiomatic-rust` | `{ spec = "idiomatic.arch/idiomatic-rust", include = ["."], params = { internal-crates = [], test-contracts = ["ryo::linter::Cache", "ryo::linter::CaseSource", "ryo::linter::Cell::File", "ryo::linter::Cell::Text", "ryo::linter::Corpus", "ryo::linter::Glob", "ryo::linter::Glob::try_from", "ryo::linter::Languages", "ryo::linter::LintRequest", "ryo::linter::MemoryBudget", "ryo::linter::Rule", "ryo::linter::RuleApplicability::Always", "ryo::linter::RuleId", "ryo::linter::Slot::Is", "ryo::linter::SourceLanguage::Recognized", "ryo::linter::SourceText", "ryo::linter::WorkerPool", "ryo::linter::WorkerPool::from", "ryo::linter::Workers", "ryo::query::RowLimit", "ryo::query::RunRequest", "ryo::query::RyoQlQuery", "ryo::query::ValidateRequest", "ryo::query::run", "ryo::query::validate", "ryo::languages::LanguageConnection", "ryo::linter::FilePath", "ryo::linter::Linter::lint", "ryo::query::ValidateError::Refused"], apart = "crates/languages", allowed-paths = ["**/*_test.rs", "**/src/inbound/use_cases/*/acceptance.rs", "**/tests/**", "**/benches/**", "**/benchmarks/provider/**", "**/test.rs"], heap-accounting-owners = [], libraries = ["winnow::*", "blake3::*", "sysinfo::*", "rayon::*", "postcard::*"] } },` Owner, 28 Nov ("no public contracts have plain types"): `allowed-paths` drops `**/constants.rs`, `**/errors.rs`, `**/schemas.rs`, `cli/src/**`, `cli/build.rs`, `**/fixtures/**`, `**/fixtures.rs`; `internal-crates` is empty, so `no-sync-in-public-api`, `no-public-options` and `no-reexports` read every crate's public items (the drafts obey them now) |
| 185, 186 | provider imports, the language spec | section 2, languages |

## 4. New versions of shared definitions the new tree needs (never edits)

| definition | why | the new version |
|---|---|---|
| `idiomatic.ryo/language` 0.4.18 -> 0.5.0 | hard-codes `ryo::languages::Parse`/`Project`, contracts at `src/inbound/contracts/{parse,project}`, the SDK as a language's one dependency (V89, V91) | contracts at `src/inbound/use_cases/{walk,project}` implementing `ryo_language::inbound::use_cases::walk::interface::WalkUseCase` and `...::project::interface::ProjectUseCase`; `language-depends-on-ryo-only` names `idiomatic-sh-ryo-language`; `semantics-in-parse` reads the walk; item traits `ryo_language::FillItem`, `ryo_language::ManifestItem` |
| `idiomatic.ryo/contract` 0.7.1 -> 0.8.0 | the contract trait paths (V91) | `trait` params `ryo_language::inbound::use_cases::{walk,project}::interface::*UseCase`; `contract-implements` over the same |
| `idiomatic.arch/cli` 0.13.0 -> 0.14.0 [new: PICKS 29 Nov, pick 10 (owner: "sure whatever those look fine"; cli decision 9)] | 0.13.0's templates write a progress layer as `Option`, an exit code as a bare `u8`, a dry run as a bare `bool` and every item public, against the owner's no-Option, no-bare-type and use-cases-only rules | the templates `output-progress` (`ProgressLine { Drawn, Silent }`), `outcome` (`code -> ExitStatus`), `outcome-remedy` (`Next::{Fix, Run}(RemedyText)`), `output-dry-run` (`DryRun`), `edge` (Ryo's typed fields), no `cli-timings` template (no `--timings`, no `src/timings.rs`; the progress line's subscriber is installed by `output-progress`'s `install`) [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: was "`cli-timings` (`EventName`)", and every template item but `resources::{command, run}` `pub(crate)`; locked by Ryo's `tastemaker.lock` alone; Tastemaker's and Asymptote's command lines keep 0.13.0 until they move |
| `idiomatic.ryo/benchmark-linter` 0.2.5 -> 0.2.6 [changed: CONSIST 28 Nov (bead .111 item h)] | the restored `composition/profile.rs` of the three linter benches (benchmarks decision 4) needs main's `composition-profile` entry, which the tip deleted from 0.2.5 in place (main and tip both call it 0.2.5) | 0.2.5 plus main's `{ alias = "composition-profile", template = "composition-profile", file = "composition/profile.rs", .. }` (f4ae3bd802:crates/ryo/tastemaker/specs/benchmark-linter/0.2.5/spec.toml:273), its imports re-pointed from `ryo_benchmark::` to the tip's `benchmark::`; the three linter benches' entries name `benchmark-linter@0.2.6` |
| 7 shared rows that hard-code `cli/` or `languages/**` (`io-at-boundary`, `no-temp-in-use-cases`, `repeated-string-literals`, `pub-item-unreferenced-elsewhere` x2, `one-type-per-name`, `readme-blocks-executed`) | the command line and the languages move under `crates/` (tm-rules.md summary 10) | new versions of `idiomatic-rust` (0.1.17) and `idiomatic-project` (0.3.6) whose excludes name `{cli}` and `{apart}` params, set here to `crates/edges/idiomatic-sh-ryo` and `crates/languages`. ASSETS 29 Nov: made (`tm-assets/tastemaker/specs/idiomatic-rust/0.1.17`, `.../idiomatic-project/0.3.6`); `cli` is a new `string` param of both, `apart` becomes a `string`; the line-125 entry adds `cli = "crates/edges/idiomatic-sh-ryo"`, `apart = "crates/languages"`, and the idiomatic-project entry `params = { cli = "crates/edges/idiomatic-sh-ryo" }` |
| `no-public-options` 0.2.0 -> 0.3.0 (in `idiomatic-rust` 0.1.17) | owner: no `Option` anywhere public; the rule reads only public fields and excludes `dtos.rs`, `schemas.rs` | reads public fields, parameters and returns, with no file excluded. ASSETS 29 Nov: not made; it changes what the rule reads, not a path, so 0.1.17 carries only the path params and this goes in its own version |
| `use-case/use-case-ports` 0.1.3 -> 0.2.0 (settled 28 Nov by PATTERN.md rule 3, DI bead .114: execute 7 and lint 7 are "generic ports, per PATTERN.md"; form B's `<Name>Env` trait beside the struct in `use_case.rs` is admitted as the struct's one parameter) | a use case generic over another use case whose methods are generic over the store keeps the per-cell reads static (perf row 39; table spike +0.7% for a `dyn`) | admits a struct type parameter bounded by a use-case trait or by a domain interface (a trait of a `domain-packages` crate: `ryo_table::Tables`, `ryo_operators::Run`, `ryo_programs::Load`, ...); every other field stays `Arc<dyn <Name>Port>` (bead .107: `TablePort` is `ryo_table::Tables`). ASSETS 29 Nov: not made; the stub run shows it is needed (use-case-ports 0.1.3 refuses execute's `E`, lint's `E` and project's `F`), together with a use-case spec 0.1.4 on `kind-suffix`/`interface-shape` 0.2.0 (execute's `ScanUseCase: ScanWorkers` reads as two interfaces under 0.1.0) |
| `idiomatic.arch/nu-hex` placement for the eight logic-only crates | owner, 28 Nov: a tiny set of design primitives for logic-only crates | DONE by bead .107: those crates place `idiomatic.arch/domain@0.1.0` (section 5), not nu-hex |
| `idiomatic.arch/domain` 0.1.0 (new) and the four versions it needs | the domain pattern (`PATTERN.md`) | section 5 |


## 5. The domain spec (bead ryo-fmx3.1.13.23.4.107, drafted 28 Nov; not reviewed)

Owner, 28 Nov: "domain we can call "domain" spec?" / "ok domain works"; "sitting the logic behind an interface (trait) IS a good idea";
"file names are design primitives". A new shared spec, never an edit: `tastemaker/specs/domain/0.1.0/spec.toml` at the repository
root, placed by the eight `domain-<name>` entries of section 2. It places a new version of the concept spec (below), which places
collection 0.1.1 and item 0.1.1 unchanged. The pattern it enforces is `PATTERN.md`.

### 5a. `tastemaker/specs/domain/0.1.0/spec.toml`

```toml
description = "One domain crate: the product's pure logic, as concepts behind interfaces."
why = "A domain crate holds logic only: no I/O, no port, no adapter, no use case. Each concept is a directory holding one interface (`interface.rs`, one trait named for the directory) and its implementation (`service.rs`), so a caller takes the concept as a generic parameter, a fixture implements the same trait for a test, and a second backend replaces the first without changing a caller. Every file is named by its primitive (interface, service, types, value, constants, errors, item); concepts, values and items are directories, and the only file named for one is its module file, which holds `mod` lines only. A concept whose interface another crate implements is a contract: its interface and the cases every implementer runs, no service. A domain crate depends only on other domain crates, so the logic below the use cases is one layer anyone can read without the outside."
specs = [
  { spec = "idiomatic.arch/concept@0.2.0", include = ["src/{concept}"], count = { min = 1 }, params = { item-trait = { param = "item-trait" }, contracts = { param = "contracts" } }, description = "The concepts of the crate, one directory each: its interface and service (or, for a contract, the cases every implementer runs), its types, values, constants, errors and collections." },
]
templates = [
  { template = "domain-root", file = "src/lib.rs", description = "The library root: one `mod` line per concept and the flat `pub use` of what the crate's listing names (interfaces and their handles, values, types, constants, errors, the collection's item trait); no item of its own." },
  { alias = "concept-module", template = "idiomatic.arch/part-module@0.1.0", file = "src/{concept:dir}.rs", description = "One concept's module file, beside its directory: its `mod` lines only." },
]
rules = [
  { rule = "domain-dependencies", include = ["Cargo.toml"], params = { domain-packages = { param = "domain-packages" } }, description = "Among the internal packages, a domain crate depends only on domain crates, under any binding, source or dependency kind (dev-dependencies included)." },
  { rule = "no-hex-folders", include = ["src/**"], description = "No `inbound`, `outbound`, `application`, `domain`, `use_cases` or `adapters` directory and no `use_case.rs`, `adapter.rs`, `factory.rs` or `schemas.rs`: a domain crate is its concepts, and a port, an adapter or a use case means the logic touches the outside and belongs in a nu-hex crate." },
  { rule = "root-declares", include = ["src/lib.rs"], description = "The root holds only `mod` lines, `pub use` lines and crate attributes: no item and no function of its own." },
  { rule = "idiomatic.arch/io-at-boundary@0.3.0", include = ["src/**"], exclude = ["**/*_test.rs", "**/fixtures.rs", "**/fixtures/**"], description = "No file reaches the file system, the network, the clock, the environment or a process: a domain crate has no boundary to reach them through." },
  { rule = "idiomatic.arch/orphan-rust-files@0.1.0", include = ["**"], exclude = ["**/tests/fixtures/**", "**/tests/ui/**"], description = "Every Rust file of the crate is a module its root reaches." },
  { rule = "idiomatic.arch/no-default-trait-methods@0.1.0", include = ["src/**/interface.rs"], description = "An interface gives none of its methods (or its handles' methods) a body: adding a method breaks every implementer, fixtures included, until it answers." },
  { rule = "idiomatic.arch/no-runtime-fixtures@0.2.0", include = ["src/*.rs"], exclude = ["src/fixtures.rs"], description = "Neither the root nor a concept's module file reads a `fixtures` module outside its `fixtures` gate." },
  { rule = "idiomatic.arch/hollow-artifacts@0.1.0", include = ["src/*.rs"], description = "No root or module file is only comments and imports." },
]

[params]
contracts = { type = "list<string>", description = "The concept directories whose interface another crate implements (`tables`: outbound/store implements `ryo_table::Tables`; `row_writer`: outbound/language implements `ryo_relations::RowWriter`). Such a concept has `interface.rs` and `fixtures/contract.rs`, and no `service.rs`. `[]` when none. Required, so each product states it." }
item-trait = { type = "list<string>", description = "As the collection spec's: the `<collection>=<trait path>` pairs whose items implement a trait of another crate; such a collection has no interface.rs. `[]` when none. Required." }
domain-packages = { type = "list<string>", description = "The package names of the product's domain crates (Ryo: the `domain-packages` variable, section 1): the only internal packages a domain crate may depend on." }
```

Scenarios the spec ships with (each a `[[scenarios]]` with its `given.files`, as nu-hex 0.3.7's): (1) a complete domain crate,
one concept with interface, service, types, one value and its test: passes; (2) a contract concept listed in `contracts` with
interface and `fixtures/contract.rs` and no service: passes; (3) the same concept not listed in `contracts`: refused (no service);
(4) a crate with `src/outbound/x/interface.rs`: refused (`no-hex-folders`); (5) a dependency on a package outside
`domain-packages`: refused (`domain-dependencies`); (6) a concept without `interface.rs`: refused (concept 0.2.0); (7) a
`<concept>.rs` holding a function: refused (`part-module`); (8) a `pub fn` in `service.rs` outside an impl: refused
(`service-shape` 0.2.0).

### 5b. The four new versions it needs (never edits)

| definition | why | the new version |
|---|---|---|
| `idiomatic.arch/concept` 0.1.3 -> 0.2.0 | 0.1.3's service is free functions only (`service-shape`: no struct, no impl), so it cannot hold an interface's implementation; its values sit under `types/{value}/`, which makes `types.rs` a module file and plain data at once | `interface.rs` required (template `concept-interface`, which writes `pub trait {Concept}` from the directory; `kind-suffix` 0.2.0 with `kind = "concept"`; `interface-shape` 0.2.0); `service.rs` required unless the concept is in the new `contracts` param (condition `is-contract`), which instead requires `fixtures.rs` + `fixtures/contract.rs`; `service-shape` 0.2.0: the `impl <Interface> for` blocks (for `<Dir>Service` or a value of the concept), at most one `pub struct <Dir>Service` whose type parameters are bounded by domain interfaces (no `dyn` field), private free functions and `macro_rules!`; no `pub fn` outside an impl, no trait, no enum; values at `{value}/value.rs` + `{value}/value_test.rs` (optional `{value}/errors.rs`, `error-name` on it) with module file `{value}.rs` (`part-module`), replacing `types/{value}/`; nested service parts (`{*part}/service.rs`) dropped: a nested concept is a sibling concept; every other row of 0.1.3 kept, `validation-at-edges` still on `*.rs` (so never on a value's checked construction) |
| `idiomatic.arch/kind-suffix` 0.1.0 -> 0.2.0 | a domain interface has no kind suffix; table's and operators' interfaces carry handles named by associated-type bounds and method bounds, which 0.1.0 does not count as handles (V60, V62) | `kind = "concept"`: exactly one `pub` (or `pub(crate)`) trait that is not a handle, its name ending in none of `UseCase`, `Port`, `Item`, `Interface`; a handle is a trait another trait of the file returns, names as an associated-type bound, a supertrait or a method's bound |
| `idiomatic.arch/interface-shape` 0.1.0 -> 0.2.0 | "exactly one trait" refuses the handles beside an interface | exactly one trait besides its handles (as `kind-suffix` 0.2.0 defines them), no free function, no default body |
| `idiomatic.arch/nu-hex` 0.3.7 -> 0.4.0 (recommended in the same landing) | one pattern everywhere: a nu-hex crate's `src/domain/{concept}` is the same concept | places `idiomatic.arch/concept@0.2.0` with `contracts = []`; everything else of 0.3.7 unchanged; the 15 nu-hex crates' domain concepts then carry an interface and a service like the domain crates' (applied on their sheets' 5t Files and 5u, DOMAIN 28 Nov phase C: execute `Scanning`, screen `Screening`, project `Population` and `Carry` (was `handover/`), describe `Description`, cache `Records`, language `Connection` and the author-library modules; store's `tables/` implements `ryo_table::Tables`, listed in `nu-hex-store`'s `implements`, so it has no `interface.rs` of its own). STUB 28 Nov (bead .110): 0.3.7's `implements` is `list<table>` of `{ use_case, crate, interface }`, set only by a language crate, so `["ryo_table::Tables"]` was not a value it takes; 0.4.0 also takes `{ concept, crate, interface }` for a domain concept that implements another crate's contract concept (the concept then has no `interface.rs`, and its `service.rs` holds `impl <crate>::<interface> for` its values), and `nu-hex-store` writes `implements = [{ concept = "tables", crate = "ryo_table", interface = "Tables" }]`; `impl ryo_table::Tables for ryo_store::Store` type-checks in the stub workspace with its four associated types now listed |

### 5c. One new workspace rule

```toml
{ rule = "idiomatic.arch/static-domain-interfaces", include = ["crates/**/src/**/*.rs", "crates/**/Cargo.toml"], exclude = ["**/*_test.rs", "**/fixtures.rs", "**/fixtures/**", "**/tests/**"], params = { domain-packages = { variable = "domain-packages" }, dyn-allowed = ["ryo_table::TableFill", "ryo_relations::RowWriter"] }, description = "No crate names a domain interface as `dyn` (in a type, a field, a `Box`, an `Arc` or a reference): callers take it as a generic parameter, so it costs nothing at run time. `TableFill` is the one object-safe sink, crossed once per filled column at the language boundary (table sheet 5s S1); `RowWriter` is crossed once per project row (owner, 28 Nov: \"keep `dyn RowWriter`\", language summary decision 6)." },  # [changed: ASSETS 29 Nov (bead ryo-fmx3.1.13.23.4.127): the manifests are included (the rule reads which package is a domain one and its library name from them); `RowWriter` is allowed: the stub run found the language crate's six `&mut dyn ryo_relations::RowWriter`, which the owner kept],
```
New rule text (`tastemaker/rules/static-domain-interfaces/0.1.0/rule.toml`): a `dyn` path whose last segment is a trait declared in an
`interface.rs` of a `domain-packages` crate is a finding unless `dyn-allowed` lists it.

### 5d. Where an environment trait sits (`env-beside-struct`; drafted 28 Nov, bead ryo-fmx3.1.13.23.4.115; not reviewed)

PATTERN.md section 7, form B: once a service holds another crate's service or more than three collaborators, one trait
`<Name>Env: Send + Sync` names them as associated types, and the struct takes one parameter `E: <Name>Env`. Six such traits are
drafted. Three are on use cases: `ScanEnv` (execute), `CrossFileEnv` (cross_file) and `LintEnv` (lint), each in `use_case.rs`. Five are on domain services:
`LoadEnv` and `BindEnv` (programs, `load/service.rs` and `bind/service.rs`), `LowerEnv` (plan), `SyntaxEnv` and `CheckEnv` (ryoql), each in `service.rs`. Until now no rule placed them.
`use-case-ports` 0.2.0 admits a use case's env as its one parameter. `concept@0.2.0`'s `service-shape` refuses any trait in
`service.rs`. One shared rule places both kinds. Every domain and nu-hex crate takes it, through the domain spec and nu-hex 0.4.0.

```toml
{ rule = "idiomatic.arch/env-beside-struct", include = ["src/**/*.rs"], description = "A trait whose name ends in `Env` sits in the file of the struct it parameterises (`use_case.rs` for a use case, `service.rs` for a concept's service): at most one per file, named `<Struct stem>Env` (`ScanUseCaseImpl` -> `ScanEnv`, `LoadService` -> `LoadEnv`), `Send + Sync`, with associated types only (no method, no const), and that struct has exactly one type parameter, bounded by it at its impls. No `*Env` trait anywhere else." }
```

Rule text (`tastemaker/rules/env-beside-struct/0.1.0/rule.toml`), as RyoQL facts over the Rust provider:
- (a) **Placement.** A finding for every `trait` whose name ends in `Env` that is declared outside a `use_case.rs` or `service.rs`.
- (b) **One per file.** A finding when such a file declares more than one such trait.
- (c) **Shape.** A finding when the trait's name is not the file's one `*UseCaseImpl` or `*Service` struct with that suffix replaced by
  `Env`, when it is not bounded by `Send + Sync`, or when it declares a method or a const.
- (d) **The struct's parameter.** A finding when that struct has a type parameter other than the one environment, or when one of its
  `impl` blocks does not bound that parameter by the trait.

New versions it needs (never edits):
- `idiomatic.arch/concept` 0.2.0 -> 0.2.1. `service-shape` 0.2.0 -> 0.2.1 admits in `service.rs` the one trait `env-beside-struct`
  places, and nothing else changes. The domain spec 0.1.0 takes concept 0.2.1, and its `rules` list gains
  `env-beside-struct`, which includes `src/**/service.rs`.
- `use-case/use-case-ports` 0.2.0 stays. Its admission of form B is checked by (d).

ASSETS 29 Nov: made (`tm-assets/tastemaker/rules/env-beside-struct/0.1.0`). The entry includes `src/**/*.rs` (arm (a) fires only on a file the entry reads); arm (d) checks the one type parameter only, not each impl's bound (the stubs' `impl<E> X<E> { fn new(..) where E: XEnv }` and lint's unbounded `impl<E> Debug` are sound, and the compiler demands the bound where it is used); concept 0.2.1 is folded into 0.2.0 (never released). The domain spec and nu-hex 0.4.0 place it.

Scenarios: (1) `src/load/service.rs` with `pub struct LoadService<E>`, `pub trait LoadEnv: Send + Sync { type Parse: Parse; .. }`
and `impl<E: LoadEnv> Load for LoadService<E>`: passes. (2) The same trait in `src/load/types.rs`: refused (a). (3) Two `*Env`
traits in one `use_case.rs`: refused (b). (4) `LoadEnv` with a method: refused (c). (5) `LoadService<E, X>`: refused (d).

## 6. Hot data stays in the store (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116; drafted, not reviewed)

Owner, 28 Nov: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". The rule is `PATTERN.md` section 8. Five layers hold it. This section drafts layer 3, the
Tastemaker rules. Layer 1 is the shapes the compiler holds (table api.txt header, NOCOPY 28 Nov). Layer 2 is the api.txt gate
(PLAN.md section 9: every crate's generated listing equals its `api.txt`). Layer 4 is the contract tests (table 6e, store 6,
execute 6n, project 6n, screen 6). Layer 5 is the measurement gate (`gate-nocopy.md`).

Cheapest enforcement first (rust, then standard tools, then Tastemaker):
- **The compiler** holds four shapes. `Tables::Reader<'t>: TableRead + Copy` borrows the table. `ColumnRead: Copy`.
  `PlanInputs::Input<'a>: TableRead + Copy` (operators, NOCOPY 28 Nov). `ScreenFile::Reader<'r>: TableRead + Copy`. A reader
  or cursor with a buffer, a cache or drop glue fails E0204. No method outside table and store hands out `Vec<CellWord>`: the
  stub check (stub-compile.md) type-checks the listings, and the api.txt gate holds the built crates to them.
- **Clippy**, already denied by the workspace's `-D warnings`: `clone_on_copy` refuses `.clone()` on a reader or a cursor,
  since both are `Copy`. `redundant_clone` refuses a clone whose value is never used apart from the original.
- **`idiomatic.arch/static-domain-interfaces`** (section 5c, unchanged) refuses `dyn TableRead`, `dyn ColumnRead` and
  `dyn Tables`. A boxed reader would be one allocation per reader, and a `dyn` read costs +0.28% (fastapi) and +0.67%
  (dagster) in the table spike. Only `&mut dyn TableFill` is admitted (once per filled column).
- **Two new rules**, below. They cover what the compiler cannot see: a function that copies read cells into a container of
  its own, and a test-only feature that leaks into a release build.

### 6a. Two workspace rules (lines of `crates/ryo/tastemaker.toml`, beside `static-domain-interfaces`)

```toml
{ rule = "idiomatic.arch/no-cell-copies", include = ["crates/**/src/**/*.rs", "crates/**/tests/**/*.rs", "crates/**/benches/**/*.rs"], exclude = ["crates/domain/idiomatic-sh-ryo-table/**", "crates/outbound/idiomatic-sh-ryo-store/**"], params = { cell-types = ["CellWord", "*::CellWord"], lent-methods = ["read", "column", "cell", "at", "facts", "frontier", "hosted", "observation", "rows"], lent-types = ["AdmittedSubjects", "*::AdmittedSubjects"], sink-methods = ["column", "row"], fill-methods = ["take"] }, description = "The rule's scope is every crate that reads tables through the contract: the table (which defines the cells) and the store (which implements the contract and owns the cell layout) are outside it, and nothing else is; tests, fixtures and benches are inside it like any source (owner: \"No, no exception\"): a test compares through the contract's lent readers or writes its expected rows through the store's writer. Outside the table and the store, no cell read from a table is copied into a container. No type, field, signature, static or alias holds an owned list of cells. A local cell list holds only cells the function makes, and it ends in the store. Nothing lent by a table is cloned, turned into a vector or collected. The store is injected and swapped (PATTERN.md section 7), so a copy outside it would bypass the layout the store chose, and its pool and budget too." },  # [changed: VERIFY 29 Nov: the four test and fixture excludes (`**/*_test.rs`, `**/fixtures.rs`, `**/fixtures/**`, `**/tests/**`) removed and `tests/` and `benches/` brought into the include (owner: "No, no exception"; "more types should make you move faster"); the two kept excludes are the rule's scope, said in the description; relations' item tests (79 rows in domain/relations/tests.tsv, 2 in languages/tests.tsv) restated to write through `TableWrite::row` and compare through `TableRead::cell`]
{ rule = "idiomatic.arch/test-only-features", include = ["crates/**/Cargo.toml"], params = { features = ["idiomatic-sh-ryo-measure/fixtures", "idiomatic-sh-ryo-language/fixtures", "idiomatic-sh-ryo-table/fixtures", "idiomatic-sh-ryo-tree/fixtures", "idiomatic-sh-ryo-relations/fixtures", "idiomatic-sh-ryo-screen/fixtures", "idiomatic-sh-ryo-scheduler/fixtures", "idiomatic-sh-ryo-profile/fixtures", "idiomatic-sh-ryo-operators/fixtures", "idiomatic-sh-ryo-plan/fixtures", "idiomatic-sh-ryo-ryoql/fixtures", "idiomatic-sh-ryo-validate/fixtures", "idiomatic-sh-ryo-lint/fixtures", "idiomatic-sh-ryo-corpus/fixtures", "idiomatic-sh-ryo/fixtures", "idiomatic-sh-ryo-css/fixtures", "idiomatic-sh-ryo-go/fixtures", "idiomatic-sh-ryo-html/fixtures", "idiomatic-sh-ryo-json/fixtures", "idiomatic-sh-ryo-markdown/fixtures", "idiomatic-sh-ryo-python/fixtures", "idiomatic-sh-ryo-rust/fixtures", "idiomatic-sh-ryo-toml/fixtures", "idiomatic-sh-ryo-typescript/fixtures"] }, description = "A crate enables a listed `fixtures` feature (measure's recording kit, the fixture stores and sinks of table, tree, relations, screen, scheduler, and language's re-export of measure's) only under `[dev-dependencies]`; no `[features]` table lists one in `default` or in a feature of a normal dependency, except a key that is itself listed, which may list the others (language's own `fixtures` forwarding `idiomatic-sh-ryo-measure/fixtures`). So a release build of any binary carries none." },  # [changed: VERIFY 29 Nov: description restated: it named the store's `crossings` feature, gone since PROFILING 29 Nov settlement 5, and only two of the seven listed features]  # [changed: RECHECK-SHARED 29 Nov: `idiomatic-sh-ryo-language/fixtures` listed: its key forwards `idiomatic-sh-ryo-measure/fixtures` (the `RecordingCounts`, `RecordingKit`, `reports_every_point` it re-exports for the nine languages, N57), which only a listed test-only feature may do] [changed: FLAGS 29 Nov: F15: every crate's `fixtures` feature listed (inbound/describe is dropped, so not listed)]  # [changed: LAYOUT 29 Nov: nu-hex 0.4.0: profile's adapters beneath its port's `adapters/`, 10d]: + idiomatic-sh-ryo-profile/fixtures (the `instruments` port's fake)
```

Include globs for the new tree: every crate's `src/` (`crates/{domain,application,outbound,inbound,edges,languages}/*/src/**`
matches `crates/**/src/**/*.rs`). Excluded: the two crates that own cells (`crates/domain/idiomatic-sh-ryo-table`,
`crates/outbound/idiomatic-sh-ryo-store`); tests, which assert on cell lists; and fixtures, which are compiled only under the
test-only `fixtures` feature. [changed: KIT-CELLS 30 Nov: owner "no exceptcion": the last two exclusions are stale since VERIFY 29 Nov (the entry above has none); tests, fixtures and benches are inside. The language test kit is in the include by name: `crates/outbound/idiomatic-sh-ryo-language/src/inbound/use_cases/walk/fixtures/kit/**` and `walk/fixtures/contract.rs` match `crates/**/src/**/*.rs`, and the nine languages' tests match `crates/**/tests/**/*.rs`. The rule saw nothing there because the kit copied cells as `CollectedWord(u64)`, a type no `cell-types` entry names. That type is gone: the kit's `Collect` hands each row's `[CellWord; N]` to ryo_table's fixture `CountingStore` writer and reads back through `TableRead`, so a copy there is a `CellWord` copy, which arms (a) to (d) report. A newtype over the cell's bits (`struct W(u64)`) stays out of reach of a syntactic rule (no type inference); outbound/language api.txt lists no such type] Placement: workspace rules, like `static-domain-interfaces`. They are not part of a crate spec,
because the cell type is the product's (`params`), not the pattern's.

### 6b. `tastemaker/rules/no-cell-copies/0.1.0/rule.toml`, as RyoQL facts over the Rust provider

Syntactic. The Rust provider has no type inference yet (semantic analysis is supported later), so every finding is read off
paths, bindings and calls. Layer 4's counting allocator and crossing counters catch what syntax cannot.
- (a) **No owned cell list in a type.** A finding for every type expression in a parameter, a return type, a struct or enum
  field, a `static`, a `const` or a `type` alias that is `Vec<C>`, `VecDeque<C>`, `Box<[C]>`, `Rc<[C]>`, `Arc<[C]>`,
  `SmallVec<[C; _]>` or `[C; _]`, with C a path ending in a `cell-types` entry (`CellWord`, imported under any alias). A
  turbofish (`collect::<Vec<CellWord>>()`) counts as a type expression too.
- (b) **A local cell list holds only cells the function makes, and ends in the store.** For every `let` whose annotation or
  initializer names such a type (`Vec::<CellWord>::with_capacity(..)`, `let v: Vec<CellWord>`), or whose initializer calls a
  `fill-source` (`fill.take()`):
  - (b1) a finding when an expression pushed, extended, inserted or assigned into it contains a call to a `lent-calls`
    method (`cursor.at(r)`, `reader.cell(r, c)`). Moving read cells into a container is the copy.
  - (b2) a finding when the binding is not consumed by a `store-sinks` call in the same function (`fill.column(v)`,
    `writer.row(&v)`, `writer.column(&v)`). A cell list that never reaches the store is a copy kept outside it.
  - (b3) a finding when the binding is returned, or stored into a field.
- (c) **Nothing lent is copied.** A finding for a call to `clone`, `to_vec`, `to_owned`, `into_boxed_slice`, `copied`,
  `cloned` or `collect` whose receiver chain starts at one of these:
  - a binding initialized by a `lent-calls` call (`let r = store.read(&t);` then `r.clone()`);
  - a field access of a `lent-types` value (`subjects.0.to_vec()`);
  - a direct `lent-calls` call (`reader.column(c).clone()`).
  A `Tables::Table` handle is not lent. Its `clone` shares, and the table contract case `a_cloned_table_shares_its_cells`
  proves that.
- (d) **No cell list from a reader by iteration.** A finding for a closure passed to `map`, `filter_map`, `flat_map` or
  `for_each` that calls a `lent-calls` method, when the chain ends in `collect`, `extend` or `push`. This is
  `(0..n).map(|r| cur.at(r)).collect::<Vec<_>>()` written without a type.

Admitted: `Vec<RowNumber>` selection lists (`TableRead::matching`, gather's rows) hold row numbers, not cells. A single
`CellWord` in a binding or a `Demand::Key`. `&[CellWord]` passed to a store sink. The fill path, `take()` then `push` then
`column(v)`, which is (b) satisfied: the language fills the store's own spare and hands it back (table api.txt `TableFill::take`).

Scenarios:
1. A kernel reading a key column with `let c = r.column(k); for i in rows { probe(c.at(*i)) }` passes.
2. The same with `let mut keys = Vec::<CellWord>::with_capacity(n); keys.push(c.at(i));` is refused (b1).
3. A filler with `let mut col = fill.take(); col.push(CellWord(7)); fill.column(col);` passes.
4. That filler without `fill.column(col)` is refused (b2).
5. `struct Scratch { keys: Vec<CellWord> }` in operators is refused (a).
6. `fn words(&self) -> Box<[CellWord]>` in screen is refused (a).
7. `let r = store.read(&t); let s = r.clone();` is refused (c). Clippy's `clone_on_copy` refuses it too.
8. `subjects.0.to_vec()` in project is refused (c).
9. `(0..n).map(|i| cur.at(RowNumber(i))).collect::<Vec<_>>()` is refused (d).
10. Any of 2, 5 and 9 inside `crates/outbound/idiomatic-sh-ryo-store/src` passes, because the store owns its cells.

### 6c. `tastemaker/rules/test-only-features/0.1.0/rule.toml`, as facts over the TOML provider

- (a) A finding for a dependency entry under `[dependencies]` or `[target.*.dependencies]` whose package is the part of a
  `features` entry before the slash and whose `features` array names the part after it.
- (b) A finding for a `[features]` key (including `default`) that lists a `features` entry, except in the package that
  entry names (`idiomatic-sh-ryo-store`'s own `crossings`), and except where that package's own feature lists
  another entry of the same set (`crossings = ["idiomatic-sh-ryo-table/fixtures"]`).
- Scenarios:
  1. `[dev-dependencies] idiomatic-sh-ryo-measure = { workspace = true, features = ["fixtures"] }` in the SDK passes. [changed: RECHECK-SHARED 29 Nov: was the store's `crossings`, gone by settlement 5 (the crossing test counts through `RecordingCounts::enters`)]
  2. The same under `[dependencies]` is refused (a).
  3. `default = ["crossings"]` in the store is refused (b).
  4. `crossings = ["idiomatic-sh-ryo-table/fixtures"]` in the store passes.

New definitions this needs (never edits): `idiomatic.arch/no-cell-copies` 0.1.0 and `idiomatic.arch/test-only-features`
0.1.0, each with its scenarios. No existing version changes. `static-domain-interfaces` 0.1.0 (section 5c) is reused unchanged.

## 7. Made real (ASSETS 29 Nov, bead ryo-fmx3.1.13.23.4.127)

Every definition of sections 5, 5c, 5d and 6, and the path params of section 4, is a Tastemaker asset in the form `tastemaker/` holds at 2a207464c (`rule.toml` with its query, diagnostic and scenarios; `spec.toml` with its local rules and templates; a `CHANGELOG.md` per version that records each draft change and why). They sit at `tm-assets/tastemaker/`, ready to copy into the repository's `tastemaker/` beside the versions they follow (none is an edit). Worked in a scratch copy (`/workspaces/idiomatic-target/ryo-tm-drafts/`: `main/` is `idiomatic.arch` at 2a207464c plus these assets, `stubs-base/` the regenerated stub workspace laid out under `crates/<layer>/`), with build 139's `tm` (`/workspaces/ryo-reference-images/2a207464c/tm`, checksum verified); nothing was built.

| asset | proof |
|---|---|
| `rules/static-domain-interfaces/0.1.0` | 10 scenarios (5 pass, 5 refused) |
| `rules/test-only-features/0.1.0` | 7 scenarios (2 pass, 5 refused) |
| `rules/kind-suffix/0.2.0` | 20: 0.1.0's 15 plus 5 for `kind = "concept"` |
| `rules/interface-shape/0.2.0` | 19: 0.1.0's 14 (default bodies now refused, `default-body` split out) plus 4 |
| `rules/env-beside-struct/0.1.0` | 8 scenarios (2 pass, 6 refused) |
| `rules/no-cell-copies/0.1.0` | 13 scenarios (4 pass, 9 refused); the draft's scenario 10 is the entry's exclude, proven on the stubs |
| `rules/value-companions/0.2.0` | 5 scenarios; needed by concept 0.2.0 (0.1.0 hard-codes `types/`) |
| `specs/concept/0.2.0` (local rules `service-shape`, `concept-is-contract`, `concept-implements`; template `concept-interface`) | 10 scenarios |
| `specs/domain/0.1.0` (local rules `no-hex-folders`, `root-declares`) | 9 scenarios |
| `specs/nu-hex/0.4.0` | 0.3.7's 39 scenarios, the six with a concept rewritten to interface plus service |
| `specs/idiomatic-rust/0.1.17`, `specs/idiomatic-project/0.3.6` | 0.1.16's and 0.3.5's scenarios with `cli` placed, plus one showing `{cli}` |

Proofs (`tm-assets/proof/`): `validate.txt`, each version alone from an empty cache, then the whole package: 220 versions hold, 0 do not. `stubs-rules.txt`: the six rules over the stub workspace with the entries of `stubs-rules.tastemaker.toml` (the drafted entries, changed as below): 0 findings. `plants.txt` (`plant.sh`): one planted violation per refused arm, 28 findings, each where it was planted; the same cell copies planted in the store are not reported, nor the allowed `&mut dyn TableFill` and `&mut dyn RowWriter`. `stubs-specs.tsv`: the domain spec on the eight domain stubs and nu-hex 0.4.0 on the fifteen others, 485 findings by rule and class. Most are what the stubs leave out (tests, fixtures, derives, the crate spec's files). The rest are listed below.

Draft changes forced by expressing or running them (each also in its CHANGELOG):
1. static-domain-interfaces: the entry includes `crates/**/Cargo.toml`, since a domain package and its library name are read from the manifests. `dyn-allowed` adds `ryo_relations::RowWriter`: the stub run found the language crate's six project-row `dyn`s, which the owner kept (decision 6).
2. test-only-features: arm (b)'s two exceptions are one. A `[features]` key that is itself listed may list the others; the store's `default = ["crossings"]` is still refused.
3. kind-suffix 0.2.0: a handle is a trait another trait of the file names anywhere in its declaration. The concept's stem is checked with `pascal` of the directory; 0.1.0's text says this could not be compared.
4. interface-shape 0.2.0: no default body at all. The value-trait arm reads the root only, and admits a root that bundles the file's handles (`RowWriter: Rows<A> + Rows<B>`) and a marker handle (`Term: Copy`).
5. env-beside-struct: the entry includes `src/**/*.rs`. Arm (d) drops the per-impl bound check.
6. no-cell-copies: params are method names and path globs (no type inference: `lent-methods`, `sink-methods`, `fill-methods`, `cell-types`, `lent-types`). An impl's associated type (`type Words = [CellWord; 2]` of the relation items) is not read: it is the relations contract, on the stack, bound for a sink.
7. concept 0.2.0: 0.2.1 is folded in. New param `implements` (rows `{ concept, crate, interface }`; such a concept has no `interface.rs`). The interface template names no visibility.
8. domain 0.1.0: `domain-dependencies` is `internal-package-allowlist@0.2.0` with `allowed-packages = domain-packages`, so the spec takes `internal-packages`. The `domain-root` template is dropped (the crate spec places `src/lib.rs`).
9. nu-hex 0.4.0: concept rows go in their own param `concept-implements`, not `implements`. RyoQL's `rows` refuses rows with different keys in one list.
10. idiomatic-rust 0.1.17 and idiomatic-project 0.3.6: `cli` is a new `string` param, and `apart` becomes a `string`. `no-public-options` 0.3.0 is not in 0.1.17.

Found on the stubs, for the sheets (not rule defects): `domain-table` must list `store_factory` in `contracts` (applied above). The relations sheet puts nine collection `macro_rules!` at the crate root, where PATTERN.md puts them in `service.rs`. The plan `lower/rule_id/errors.rs` lists a struct, not one enum. The relations collection interface imports `ryo_table::{CellWord, CellKind}`, which collection 0.1.1's import allowlist refuses. The corpus `path_globs.rs` module file holds `impl TryFrom for Glob`. The stub generator writes `impl <Interface> for <value>` into the value's `value.rs`, where PATTERN.md has `service.rs` (symbols `lookup`, `intern`; tree `tree_read`, `tree_write`).

Made 29 Nov (bead ryo-fmx3.1.13.23.4.138): see section 8. Still to make: `use-case-ports` 0.2.0 with a use-case spec 0.1.4 on `kind-suffix`/`interface-shape` 0.2.0. The stub run shows both are needed: use-case-ports 0.1.3 refuses execute's and lint's `E` and project's `F`, and execute's `ScanUseCase: ScanWorkers` reads as two interfaces under 0.1.0. Also `no-public-options` 0.3.0, and the `language` 0.5.0 and `contract` 0.8.0 specs of `idiomatic.ryo`.

## 8. Made real (ASSETS 29 Nov, bead ryo-fmx3.1.13.23.4.138)

The remaining definitions of section 4 are assets now, in the same form, proved with build 139's `tm` in the scratch copy
(`/workspaces/idiomatic-target/ryo-tm-drafts/`: `main/` for `idiomatic.arch`, `ryo/` for `idiomatic.ryo` at 2a207464c laid
out as the repository holds it, `crates/ryo/tastemaker/` beside `tastemaker/`). Each version alone from an empty cache, then
the whole package: `tm-assets/proof/validate.txt`.

| asset | where | proof |
|---|---|---|
| `specs/use-case/0.1.4` with its local rule `use-case-ports` (0.2.0 form) | `tm-assets/tastemaker/specs/use-case/0.1.4` | 0.1.3's scenarios plus 4 (`environment-parameter`, `use-case-parameter`, `domain-interface-parameter` pass; `other-crate-trait-parameter` refused); places `kind-suffix` and `interface-shape` 0.2.0; new param `domain-libraries` |
| `specs/nu-hex/0.4.0` (folded in, not released) | `tm-assets/tastemaker/specs/nu-hex/0.4.0` | places `use-case` 0.1.4 and passes the new required param `domain-libraries`; its scenarios pass `[]` |
| `rules/no-public-options/0.3.0` | `tm-assets/tastemaker/rules/no-public-options/0.3.0` | 0.2.0's scenarios (the nested public field now a finding) plus `public-function-signatures` (3 findings) and `private-function-signatures` (none); no file excluded |
| `specs/idiomatic-rust/0.1.17` (folded in, not released) | `tm-assets/tastemaker/specs/idiomatic-rust/0.1.17` | places `no-public-options` 0.3.0 over every file, no exclude (a separate 0.1.18 is refused by `tm check`: a superseded version no lock reads) |
| `specs/collection/0.1.2`, and `specs/concept/0.2.0` placing it (folded in) | `tm-assets/tastemaker/specs/{collection/0.1.2,concept/0.2.0}` | the interface may import a domain crate's concept types and errors (`<crate>::<concept>::types`): relations' `RelationsItem` names `ryo_table::tables::types::{CellWord, CellKind}` |
| `idiomatic.ryo` `specs/language/0.5.0` | `tm-assets/crates/ryo/tastemaker/specs/language/0.5.0` | 0.4.18's scenarios with the contracts at `src/inbound/use_cases/{walk,project}` (`use_case.rs`, `use_case_test.rs`; `inbound.rs` declares `use_cases`), the traits `ryo_language::inbound::use_cases::{walk,project}::interface::{WalkUseCase,ProjectUseCase}`, the kit `ryo_language::contract`, the items `ryo_language::FillItem`; three expected lines one down |
| `idiomatic.ryo` `specs/contract/0.8.0` | `tm-assets/crates/ryo/tastemaker/specs/contract/0.8.0` | 0.7.1's scenarios on `use_case.rs` and the full trait paths |
| `idiomatic.ryo` `rules/language-depends-on-ryo-only/0.3.0` | `tm-assets/crates/ryo/tastemaker/rules/language-depends-on-ryo-only/0.3.0` | a language depends on `ryo_language` (package `idiomatic-sh-ryo-language`) alone; the benchmark outside dev-dependencies is now reported, which 0.2.0's description said but its query never read (three 0.2.0 scenarios do not hold under build 139's `tm`; all hold here) |
| `idiomatic.ryo` `rules/language-parts/0.2.0` | `tm-assets/crates/ryo/tastemaker/rules/language-parts/0.2.0` | 0.1.0's scenarios on the walk use case's path |

On the stubs (the regenerated stub workspace laid out under `crates/<layer>/`): the six rules of section 6 and 5d, 0
findings (`stubs-rules.txt`); `plant-new.sh` (`plants-new.txt`): `no-public-options` 0.3.0 over every source file and
`use-case-ports` 0.2.0 through the nu-hex placements, 0 findings on the clean stubs (execute's and lint's `E: <Name>Env`,
project's `F: ryo_table::StoreFactory` admitted), then 5 planted findings, each where planted (two public fields, a public
return, a public trait method's parameter; a use case's field held as a parameter bounded by `LanguagePort`), the private and
restricted functions not reported. `stubs-specs.tsv`: 501 findings, no PENDING, CONTRACT or ENTRY row left: the five that
pointed at sheets are fixed there (`domain-table` lists `store_factory`; relations' collection macros sit in
`catalog/service.rs` and each relation's in its `item.rs`, `#[macro_export]` still exporting the public one at the root;
plan's `RuleIdSchemaError` is one enum `{ Blank }`; corpus' `TryFrom<GlobSchema> for Glob` sits in
`path_globs/schemas.rs` by its listing's `[FILE ..]` tag, its input renamed `GlobSchema` for `schema-name`, and the corpus
Files paragraph names full paths; relations names the table's types by their concept module for `collection` 0.1.2), and
two more found on the way (operators' `profile` ledger, M46, is the interface `Profile` on `ProfileService`; the per-relation
macros). One row is a rule's, not a sheet's: `plugin-schemas` reads a port by its `interface.rs`, and corpus' `path_globs/`
answers lint's `PathGlobsPort` (SURFACE 28 Nov), so its schemas.rs stands at no port; a nu-hex version admitting an adapter
crate's own schemas, or `Glob` moving to lint's port, settles it. [changed: DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): settled
the second way: the path globs move whole to lint (lint and corpus sheets 5df): `Glob` and its `TryFrom<GlobSchema>` in lint's
`src/outbound/path_globs/schemas.rs` beside the port's `interface.rs`, and `nu-hex-lint` lists `plugins = ["path_globs"]`
(a glob is text a host wrote); corpus keeps no schemas.rs. Only the schema could not move: `Glob`'s field is private, and
`Glob` must sit with the calls that compile it, which corpus cannot keep without naming lint (a cycle). Read from the rule's
query, not run: the stub workspace transcribes no `schemas_test.rs` (the stubs' class "outside this bead"), and this
container's `tm` 0.1.4 does not run the 0.1.3 drafts' proofs.]

Product entries changed with them (sections 1 and 2): the variable `domain-libraries` and each nu-hex placement's
`domain-libraries = { variable = "domain-libraries" }`. The stub generator (`checks/stub-workspace.py`) gained two notation
supports: an impl line's `[FILE src/x/y.rs]` tag places the impl in that file, and a `macro` line's path places the
`macro_rules!` in that module.

## 9. Reconcile (RECONCILE 29 Nov, bead ryo-fmx3.1.13.23.4.164; reconcile.md)

The re-reviews' "Needs other crates" lines for this file, applied. Edits in place (each was / is below), then the new entries.

### 9a. Edits in place

| asked by | was | is |
|---|---|---|
| domain/table REVIEW 29 Nov item 4 | `each concept an interface and its service (domain-interfaces.md section 1).` | `each an interface and its contract cases `fixtures/contract.rs`, no service (domain-interfaces.md section 1).` |
| domain/tree REVIEW 29 Nov item 1 | `"The `tree` crate inside: two concepts, `tree_read/` and `tree_write/`; each concept an interface and its service (domain-interfaces.md section 2)."` | `"The `tree` crate inside: three concepts, `tree_read/`, `tree_write/` and `locate/`; each concept an interface and its service (domain-interfaces.md section 2)...` |
| domain/programs REVIEW 29 Nov item 9 | `"The `programs` crate (domain): a lint call's rules prepared once, frozen and shared by every worker."` | `"The `programs` crate (domain): a lint call's rules loaded once (each rule's own lowered plan, its cut and emit), then bound per worker at execute's `open` (`Bi..` |
| domain/programs REVIEW 29 Nov item 9 | `"The `programs` crate inside: one concept, `load/`; each concept an interface and its service (domain-interfaces.md section 8)."` | `"The `programs` crate inside: two concepts, `load/` and `bind/` (`BindEnv` beside `BindService` in `bind/service.rs`); each concept an interface and its service..` |
| application/project REVIEW 29 Nov item 2 (DECISIONS.md 11.1) | `{ alias = "crate-project", spec` | `{ alias = "crate-cross_file", spec` |
| application/project REVIEW 29 Nov item 2 | `description = "The `project` crate (application): the rules that look across files." }` | `description = "The `cross_file` crate (application): the rules that look across files." }` |
| application/project REVIEW 29 Nov item 2 | `{ alias = "nu-hex-project", spec` | `{ alias = "nu-hex-cross_file", spec` |
| application/project REVIEW 29 Nov item 2 | `description = "The `project` crate inside: its use cases` | `description = "The `cross_file` crate inside: its use cases` |
| application/project REVIEW 29 Nov item 2 | `description = "project depends only on the crates its sheet imports` | `description = "cross_file depends only on the crates its sheet imports` |
| outbound/corpus REVIEW 29 Nov item 1 (the path globs are lint's since DATAFLOW 29 Nov) | `"The `corpus` crate (outbound): the files a request covers, and path globs."` | `"The `corpus` crate (outbound): the files a request covers."` |
| edges/sdk REVIEW 29 Nov item 4 | `path = \"ryo_corpus::PathGlobsError\", as = \"PathGlobsError\"` | `path = \"ryo_lint::PathGlobsError\", as = \"PathGlobsError\"` |
| edges/cli REVIEW 29 Nov item 2: the alias named `crate-<name>` as every other crate's | `{ alias = "cli-crate", spec = "idiomatic.arch/crate"` | `{ alias = "crate-cli", spec = "idiomatic.arch/crate"` |
| edges/cli REVIEW 29 Nov item 2: main's params | `params = { library = "ryo_cli", markdown = "offered", product = "ryo", writes = [] }` | `params = { library = "ryo_cli", markdown = "offered", product = "ryo", writes = [], probe = "`query run` of a comment query over one `smoke.rs`", languages = "l..` |
| edges/sdk REVIEW 29 Nov item 4 (sheet 5r, Tastemaker paths E3: 25 kept, 4 renamed, the describe and `ReadItem` paths gone) | `test-contracts = [...the 35 SDK paths of line 125, with `ryo::linter::WorkerPool::from` kept, `ryo::linter::Glob::try_from` kept...]` | `test-contracts = ["ryo::linter::Cache", "ryo::linter::CaseSource", "ryo::linter::Cell::File", "ryo::linter::Cell::Text", "ryo::linter::Corpus", "ryo::linter::Gl..` |
| benchmarks REVIEW 29 Nov item 3 (nu-hex 0.4.0 requires the param) | `{ alias = "nu-hex-benchmark", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark"], params = { exposed = [], plugins = [], implements = [], concept-imp..` | `{ alias = "nu-hex-benchmark", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark"], params = { exposed = [], plugins = [], implements = [], concept-imp..` |
| benchmarks REVIEW 29 Nov item 3 | `{ alias = "nu-hex-benchmark-contracts", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark_contracts"], params = { exposed = [], plugins = [], implemen..` | `{ alias = "nu-hex-benchmark-contracts", spec = "idiomatic.arch/nu-hex", include = ["tools/benchmark_contracts"], params = { exposed = [], plugins = [], implemen..` |
| benchmarks REVIEW 29 Nov item 3 | `include = ["tools/benchmark/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-benchmark-contrac..` | `include = ["tools/benchmark/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-benchmark-contrac..` |
| domain/tree item 1, domain/relations item 1, application/screen item 5, outbound/scheduler item 4 REVIEW 29 Nov | `params = { features = ["idiomatic-sh-ryo-store/crossings", "idiomatic-sh-ryo-table/fixtures"] }` | `params = { features = ["idiomatic-sh-ryo-store/crossings", "idiomatic-sh-ryo-table/fixtures", "idiomatic-sh-ryo-tree/fixtures", "idiomatic-sh-ryo-relations/fixt..` |
| domain/programs REVIEW 29 Nov item 9 (`BindEnv`); application/project's `CrossFileEnv` (operators' item 4, tree's item 3: five collaborators, form B) | `drafted. Two are on use cases: `ScanEnv` (execute) and `LintEnv` (lint), each in `use_case.rs`. Four are on domain services:
`LoadEnv` (programs), `LowerEnv` (p..` | `drafted. Three are on use cases: `ScanEnv` (execute), `CrossFileEnv` (cross_file) and `LintEnv` (lint), each in `use_case.rs`. Five are on domain services:
`Loa..` |
| domain/relations REVIEW 29 Nov item 1 | `domain-relations` description: "`description/`, `terms/`, `cells/`, and the contract `row_writer/`" | "`description/` (its types in `description/types.rs`), `terms/`, `cells/`, the contract `row_writer/` and the crate-private `form/`" |

### 9b. The nine languages' `crate-<lang>` and `nu-hex-<lang>` entries (languages' REVIEW 29 Nov item 3; sheet 5r item 3), beside the `language` spec of section 2

```toml
{ alias = "crate-css", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-css"], params = { package = "idiomatic-sh-ryo-css", library = "ryo_css", binary = "absent", distribution = "absent" }, description = "The `css` language crate." },
{ alias = "nu-hex-css", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-css"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `css` language crate inside, beside the `language` spec." },
{ alias = "crate-go", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-go"], params = { package = "idiomatic-sh-ryo-go", library = "ryo_go", binary = "absent", distribution = "absent" }, description = "The `go` language crate." },
{ alias = "nu-hex-go", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-go"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `go` language crate inside, beside the `language` spec." },
{ alias = "crate-html", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-html"], params = { package = "idiomatic-sh-ryo-html", library = "ryo_html", binary = "absent", distribution = "absent" }, description = "The `html` language crate." },
{ alias = "nu-hex-html", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-html"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `html` language crate inside, beside the `language` spec." },
{ alias = "crate-json", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-json"], params = { package = "idiomatic-sh-ryo-json", library = "ryo_json", binary = "absent", distribution = "absent" }, description = "The `json` language crate." },
{ alias = "nu-hex-json", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-json"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `json` language crate inside, beside the `language` spec." },
{ alias = "crate-markdown", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-markdown"], params = { package = "idiomatic-sh-ryo-markdown", library = "ryo_markdown", binary = "absent", distribution = "absent" }, description = "The `markdown` language crate." },
{ alias = "nu-hex-markdown", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-markdown"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `markdown` language crate inside, beside the `language` spec." },
{ alias = "crate-python", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-python"], params = { package = "idiomatic-sh-ryo-python", library = "ryo_python", binary = "absent", distribution = "absent" }, description = "The `python` language crate." },
{ alias = "nu-hex-python", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-python"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `python` language crate inside, beside the `language` spec." },
{ alias = "crate-rust", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-rust"], params = { package = "idiomatic-sh-ryo-rust", library = "ryo_rust", binary = "absent", distribution = "absent" }, description = "The `rust` language crate." },
{ alias = "nu-hex-rust", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-rust"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `rust` language crate inside, beside the `language` spec." },
{ alias = "crate-toml", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-toml"], params = { package = "idiomatic-sh-ryo-toml", library = "ryo_toml", binary = "absent", distribution = "absent" }, description = "The `toml` language crate." },
{ alias = "nu-hex-toml", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-toml"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `toml` language crate inside, beside the `language` spec." },
{ alias = "crate-typescript", spec = "idiomatic.arch/crate", include = ["crates/languages/idiomatic-sh-ryo-typescript"], params = { package = "idiomatic-sh-ryo-typescript", library = "ryo_typescript", binary = "absent", distribution = "absent" }, description = "The `typescript` language crate." },
{ alias = "nu-hex-typescript", spec = "idiomatic.arch/nu-hex", include = ["crates/languages/idiomatic-sh-ryo-typescript"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `typescript` language crate inside, beside the `language` spec." },
```

### 9c. Benchmarks' new allowlists (benchmarks' REVIEW 29 Nov item 3)

```toml
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/ryo/benchmarks/lint_images/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-python", "idiomatic-sh-ryo-typescript", "idiomatic-sh-ryo-rust", "idiomatic-sh-ryo-measure", "idiomatic-sh-ryo-profile"] } },  # [changed: RECHECK-SHARED 29 Nov: measure and profile_tools added (E2): the `*_metered` images build the real kit from profile_tools' adapters, pass it to `Linter::instrumented` and install `ryo_measure::CountingAllocator` as their `#[global_allocator]`]  # [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the `*_metered` images take the real kit from idiomatic-sh-ryo-profile (optional, behind the images' own `metered` feature), was idiomatic-sh-profile-tools]
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["tools/profile_tools/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [] } },  # [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real adapters left for idiomatic-sh-ryo-profile; the observer runner names no Ryo crate] [was: ["idiomatic-sh-ryo-measure"] }  }]
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/outbound/idiomatic-sh-ryo-profile/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-measure"] }, description = "profile depends on measure only: it implements the nine tool contracts." },  # [new: changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"; changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: RunCounters' `ThreadCpuClock` moved here from the scheduler]
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-python", "idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts"] } },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-typescript", "idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts"] } },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = ["idiomatic-sh-ryo-sdk", "idiomatic-sh-ryo-rust", "idiomatic-sh-benchmark", "idiomatic-sh-benchmark-contracts"] } },
```

```toml
{ alias = "crate-profile-tools", spec = "idiomatic.arch/crate", include = ["tools/profile_tools"], params = { package = "idiomatic-sh-profile-tools", library = "profile_tools", binary = "absent", distribution = "absent" }, description = "The `profile_tools` library of the harness: heaptrack, perf and Callgrind observers for the collector's `profile` command; it implements no port (benchmarks decision 4, PICKS 29 Nov pick 12)." }  # [changed: RECHECK-SHARED 29 Nov: "and the real adapters of `ryo_measure`'s eight tool contracts" added (PROFILING 29 Nov, profiling.md 1.2)]  # [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real adapters left for idiomatic-sh-ryo-profile]
{ alias = "crate-profile", spec = "idiomatic.arch/crate", include = ["crates/outbound/idiomatic-sh-ryo-profile"], params = { package = "idiomatic-sh-ryo-profile", library = "ryo_profile", binary = "absent", distribution = "crates-io" }, description = "The `profile` crate (outbound, published): every real measuring tool, one adapter of its `instruments` port (an `InstrumentsPort`, whose supertrait is `ryo_measure::Instruments`) per tool, and a tenth adapter, `InstrumentsOnAdapter` (`factory::on()`), every tool at once; a caller opts in, no default build links it." },  # [new: changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]   // [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]  # [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was "and the application service `InstrumentsOnService`, every tool at once"]
```

DECIDED (PICKS 29 Nov, pick 12; owner: "sure whatever those look fine"): profile_tools lives where main and the tip have it, a library of the harness at `tools/profile_tools` implementing no port; main's `ProfileToolsPort` and its `linux` adapter come back inside tools/benchmark (benchmarks decision 4). [was: DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) benchmarks decision 4 (profile_tools)]

### 9d. Rules the reviewers drafted, placed (workspace lines of `crates/ryo/tastemaker.toml`, beside `static-domain-interfaces`)

```toml
{ alias = "lint-path-never-checks", rule = "idiomatic.ryo/no-path-to", include = ["crates/inbound/idiomatic-sh-ryo-lint/src/**/*.rs", "crates/domain/idiomatic-sh-ryo-programs/src/**/*.rs", "crates/application/**/src/**/*.rs"], exclude = ["**/*_test.rs", "**/fixtures.rs", "**/fixtures/**"], params = { forbidden = ["ryo_ryoql::*Check", "ryo_ryoql::*CheckService", "ryo_ryoql::*check", "ryo_ryoql::*check_parsed"] }, description = "The lint path reads RyoQL through `Parse` only, so the front checks (`Check`, about 62.5% of a one-file run when fused, perf row 48) never run per lint call (perf row 1). Planted fault: a `use ryo_ryoql::Check;` in programs' `load/service.rs` is refused; the same line in validate's use case passes." },
{ alias = "one-place-spreads-jobs", rule = "idiomatic.arch/client-at-adapter", include = ["crates/{domain,application,outbound,inbound,edges}/**/src/**/*.rs"], exclude = ["**/fixtures/**", "**/*_test.rs"], params = { libraries = ["rayon::*"] }, description = "Only an adapter names rayon: jobs are spread through ryo_scheduler's port (the scheduler's two rayon adapters; no engine crate spreads jobs itself)." },
{ alias = "the-sdk-picks-nothing-below", rule = "idiomatic.ryo/the-sdk-picks-nothing-below@0.1.0", include = ["crates/edges/idiomatic-sh-ryo-sdk/src/**/*.rs"], exclude = ["**/*_test.rs"], description = "The edge keeps no process-global state and picks no allocator: a finding for each `static` item, each `thread_local!` call, each path naming `OnceLock`, `LazyLock` or `OnceCell`, and each `#[global_allocator]`; the caller's choices (the cache, the pool) reach the composition only as `Linter::new`'s arguments (promise 5). Scenarios: a `static LINKED: OnceLock<..>` in `lint/entry.rs` is refused; the same in a `*_test.rs` passes; a `const` passes." },
```

- `lint-path-never-checks`: domain/ryoql REVIEW 29 Nov item 3, as drafted in ryoql sheet 5t (intent, globs, planted fault).
- `one-place-spreads-jobs`: outbound/scheduler REVIEW 29 Nov item 4, as drafted in scheduler sheet 5t.
- `the-sdk-picks-nothing-below` 0.1.0: edges/sdk REVIEW 29 Nov item 5, as drafted in SDK sheet 5r; its rule text goes to `tm-assets/tastemaker/rules/the-sdk-picks-nothing-below/0.1.0/` when the assets are made (tm-rules.md lists it).
- `use-case-ports` (inbound/lint REVIEW 29 Nov item 7, nothing required): its 0.2.0 generic form (section 4) admits `RowsUseCaseImpl<E>`'s `LintUseCaseImpl<E>` field as it admits `scan: E::Scan`; no change.

### 9e. Waiting on the owner (none since PICKS 29 Nov)

- edges/cli REVIEW 29 Nov item 2, the `idiomatic.arch/cli` 0.14.0 draft: placed in section 4 and on the edges/cli line (PICKS 29 Nov, pick 10; was WAITING cli decision 9).
- benchmarks REVIEW 29 Nov item 3, `crate-profile-tools`: placed in 9c (PICKS 29 Nov, pick 12).

## 10. Profiling by the injected kit (PROFILING 29 Nov, bead ryo-fmx3.1.13.23.4.166; profiling.md)

SIMPLER and ADAPTERS 29 Nov (owner, 29 Nov: "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in"): the kit of nine slots is gone. `ryo_measure` holds one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes and one Off, `InstrumentsOff`, which every default composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Every real tool is one adapter of the same trait in `ryo_profile` (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool, built by `factory::on()` [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]): what is measured is decided by the adapter an edge passes to `new`. No cargo feature and no runtime tool list anywhere; the command line package ships two binaries, `ryo` (passes `InstrumentsOff`, links no ryo_profile code) and `ryo-profile` (passes `factory::on()` or the one adapter `--tool <name>` names); the `*_metered` images pass an adapter in their `main`. Build 139's printed clock keys are `InstrumentsRunCountersAdapter`' readings at the owners' points (no engine crate reads a clock; execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed). G5 is checked per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 is "the `ryo` binary links no ryo_profile code"; `every-tool-has-off` is retired (one Off for the one trait). Text below that speaks of slots, a kit or a `profile` feature is the record. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] The rules `service-takes-instruments`, `instruments-composed-at-edge` (no engine crate, the SDK, no gate image and the `ryo` binary never name `ryo_profile`), `no-local-timing` and `measure-is-pure` keep their meaning with these names.


Owner, 29 Nov: "B"; "the way that we inject tools, we should have a data structure which holds all of our tools and we inject
that. That way we are necessarily including all of our tools in every single instance of it."; "Yes and then this needs to
be enforced for Tastemaker". Edits in place: section 1's `domain-libraries` gains `ryo_measure` and `internal-packages`
gains `idiomatic-sh-ryo-measure`; 6a's `test-only-features` gains `idiomatic-sh-ryo-measure/fixtures`. The morning drafts'
profiling rules (`interface-measured`, `meter-at-edge`, `no-meter-per-cell`, written for attributes on traits in profiling.md)
were never entries here; they are withdrawn with that design and replaced by the five below.

### 10a. domain/measure (crate number 24)

```toml
{ alias = "crate-measure", spec = "idiomatic.arch/crate", include = ["crates/domain/idiomatic-sh-ryo-measure"], params = { package = "idiomatic-sh-ryo-measure", library = "ryo_measure", binary = "absent", distribution = "absent" }, description = "The `measure` crate (domain): the instruments kit every service takes through `new`, each tool's contract and its zero-sized Off; contracts only." },
{ alias = "domain-measure", spec = "idiomatic.arch/domain", include = ["crates/domain/idiomatic-sh-ryo-measure"], params = { contracts = ["instruments", "clock", "allocations", "counts", "trace", "instructions", "samples", "heap", "hardware", "run_counters"], item-trait = [], domain-packages = { variable = "domain-packages" }, internal-packages = { variable = "internal-packages" } }, description = "The `measure` crate inside: the kit contract `instruments/`, one concept per tool (its interface and its Off service), and the `kit/` value." },
{ rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-measure/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [] }, description = "measure depends on no Ryo crate." },
```

### 10b. Five workspace rules (lines of `crates/ryo/tastemaker.toml`, beside `static-domain-interfaces`)

```toml
{ alias = "service-takes-instruments", rule = "idiomatic.ryo/service-takes-instruments@0.1.0", include = ["crates/{domain,application,outbound,inbound}/*/src/**/*.rs", "crates/languages/*/src/**/*.rs"], exclude = ["crates/domain/idiomatic-sh-ryo-measure/**", "**/*_test.rs", "**/fixtures.rs", "**/fixtures/**"], params = { kit-trait = "ryo_measure::Instruments", crossed-from = "CROSSED" }, description = "Every public constructor of a service, adapter or use-case implementation whose interface is CROSSED per file, step, worker or request (read from the CROSSED lines; `Stores::new`, the adapters' factories and every `<Name>UseCaseImpl::new` included) takes a parameter bounded by `ryo_measure::Instruments`, generic: never `dyn Instruments`, never built inside the crate; a unit service crossed per element takes none, by this scope (settlement 3, 29 Nov)." },
{ alias = "instruments-composed-at-edge", rule = "idiomatic.ryo/instruments-composed-at-edge@0.1.0", include = ["crates/**/src/**/*.rs", "crates/**/Cargo.toml", "benchmarks/**/Cargo.toml"], exclude = ["crates/outbound/idiomatic-sh-ryo-profile/**", "tools/**", "**/*_test.rs", "**/fixtures.rs", "**/fixtures/**", "**/tests/**", "**/benches/**"], params = { real-tools = ["ryo_profile::*", "idiomatic-sh-ryo-profile", "profile_tools::*", "idiomatic-sh-profile-tools", "InstrumentsRunCountersAdapter", "GateKit", "Kit::all_on"], off-suffix = "Off", product-tools = [], opt-in = { feature = "profile", packages = ["crates/edges/idiomatic-sh-ryo/Cargo.toml"], images = ["crates/ryo/benchmarks/lint_images/Cargo.toml#metered"] } }, description = "No product or gate composition holds a real tool: every `Kit` slot outside the opt-in is a `<Tool>Off` (the kit is `InstrumentsOff`), and `product-tools` is empty (RunCounters included). A real tool type (`ryo_profile` adapters, `Kit::all_on`, any non-Off slot) and the dependency on idiomatic-sh-ryo-profile appear only in the crate itself, under the command line package's second binary `ryo-profile` (the dependency `optional = true`, the feature absent from `default`, every use under `#[cfg(feature = \"profile\")]`) and in the lint images' `metered` feature; the SDK and every engine crate never name it." },  # [changed: changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `product-tools = ["ryo_scheduler::outbound::run_clock::*", "ryo_scheduler::GateKit"]` (the one real tool of the product kit, RunCounters' `InstrumentsRunCountersAdapter`, O8) and `exclude` of crates/edges/**] [changed: changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the opt-in `profile` feature and the metered images are the only places a real tool is composed]   // [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
{ alias = "measure-is-pure", rule = "idiomatic.arch/internal-package-allowlist", include = ["crates/domain/idiomatic-sh-ryo-measure/Cargo.toml"], params = { internal-packages = { variable = "internal-packages" }, allowed-packages = [], external-packages = [] }, description = "domain/measure depends on no crate: it holds contracts, Off types and the std-only counting allocator." }  # [changed: RECHECK-SHARED 29 Nov: was "depends on no Ryo crate and no outside crate: it holds only contracts and Off types"; `CountingAllocator` is in ryo_measure proper, std only (O3)],
{ alias = "every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)", rule = "idiomatic.ryo/every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)@0.1.0", include = ["crates/domain/idiomatic-sh-ryo-measure/src/**/*.rs"], exclude = ["**/*_test.rs"], params = { kit-trait = "Instruments", kit-value = "Kit", off-suffix = "Off" }, description = "Every tool trait in ryo_measure has a zero-sized `<Tool>Off` implementing it and a slot (an associated type of `Instruments`, a parameter of `Kit`)." },   // [changed: SIMPLER 29 Nov: owner "simplify it"]
{ alias = "no-local-timing", rule = "idiomatic.arch/client-at-adapter", include = ["crates/{domain,application,inbound}/**/src/**/*.rs", "crates/outbound/idiomatic-sh-ryo-{language,store,cache,corpus,scheduler}/src/**/*.rs", "crates/languages/**/src/**/*.rs", "crates/edges/idiomatic-sh-ryo-sdk/src/**/*.rs", "crates/edges/idiomatic-sh-ryo/src/**/*.rs"], params = { libraries = ["std::time::Instant", "std::time::SystemTime", "cpu_time::*", "tracing::span", "tracing::info_span", "crabgrind::*", "perf_event::*"] }, description = "The rule's scope is the engine crates: every domain, application and inbound crate, the nine languages, the outbound crates language, store, cache, corpus and scheduler, the SDK edge and the command line edge (both binaries, `ryo` and `ryo-profile`); their tests and fixtures are inside it like any source (owner: \"No, no exception\"). One crate is outside it, and nothing else: `idiomatic-sh-ryo-profile`, the one crate whose purpose is to read clocks (every real measuring tool, which only an edge that opts in links). The command line has no `--timings` view: timing a run is the `ryo-profile` binary passing a `ryo_profile` adapter, whose lines it prints. No crate in scope calls a clock, an allocator counter, a tracing span or a profiler itself; it measures only through the injected `ryo_measure::Instruments`." },  # [changed: TIMING-SCOPE 29 Nov: owner "No, no exception": the scope is the `include` globs (the outbound crates named, the SDK edge added), stated in the description as `no-cell-copies` states its own; was `include` of every outbound crate and `exclude = ["crates/outbound/idiomatic-sh-ryo-profile/src/outbound/instruments/adapters/**", "**/*_test.rs", "**/fixtures/**", "**/benches/**"]` (LAYOUT 29 Nov): an exclusion of files inside the scope; `**/benches/**` matched nothing under the `src/` globs]  # [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: the command line edge `idiomatic-sh-ryo` is back inside the `include` (its `--timings`, `TimingsView` and every `Instant` and `tracing` span read in it are gone, F10); only `idiomatic-sh-ryo-profile` stays outside; was outside, with "and the command line edge `idiomatic-sh-ryo`, whose `--timings` view (F10) is the user's own timing output, read from `std::time::Instant` and `tracing` spans" in the description
```

`service-takes-instruments`, `instruments-composed-at-edge` and `every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)` are new rules (RyoQL facts over the Rust [changed: SIMPLER 29 Nov: owner "simplify it"]
provider, as `no-cell-copies` in 6b); their texts go to `tm-assets/tastemaker/rules/<name>/0.1.0/` with a planted scenario each
when the assets are made. `measure-is-pure` and `no-local-timing` reuse existing rules (`internal-package-allowlist`, here with
an `external-packages` list, which that rule needs as a new parameter; `client-at-adapter`). [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: O8 is superseded by the owner's "wrong": the product and gate images compose `AllOff`, RunCounters Off; `ThreadCpuClock` is `ryo_profile`'s adapter, composed only by an opt-in caller; `no-local-timing` is unchanged (it names an outside clock only in an adapter, now `ryo_profile`'s); the text that follows is the superseded record.] O8, decided 29 Nov
by the coordinator: build 139's printed clocks (M18 `ScanClocks`, M33 `spread`'s `child_cpu`, the `CHECK_SESSION live` phase
keys) read the kit's ninth slot, `RunCounters`; its real adapter `InstrumentsRunCountersAdapter` is the scheduler's outbound adapter [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
(`client-at-adapter` names an outside clock only in an adapter), and the product and gate images compose it in
`ryo_scheduler::GateKit`, so `no-local-timing` holds with no exception. The store's `crossings` feature is gone (settlement 5:
its crossing test counts through `RecordingInstruments::enters`), so 6a's list no longer names it. The counting allocator is [changed: SIMPLER 29 Nov: owner "simplify it"]
`ryo_measure::allocations::counting_allocator::value::CountingAllocator`, in ryo_measure proper (std only; not under `fixtures`), so the metered
images and the engine crates' allocation tests take the one definition without a test-only feature. [changed: VERIFY 29 Nov: path `ryo_measure::allocations::counting_allocator::value::CountingAllocator`, as domain/measure/api.txt:232; was `ryo_measure::allocation::service::CountingAllocator`] [changed: RECHECK-SHARED 29 Nov: was
`ryo_measure::fixtures::allocation::service::CountingAllocator` (settlement 4), under the listed `idiomatic-sh-ryo-measure/fixtures`]

### 10c. Which rules hold which crate

| Crate | Rules of 10b that hold it |
|---|---|
| domain/measure | `measure-is-pure`, `every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)` (and its 10a entries) | [changed: SIMPLER 29 Nov: owner "simplify it"]
| domain/table, symbols, relations | `instruments-composed-at-edge`, `no-local-timing`; `service-takes-instruments` holds with nothing to check (no constructor crossed per file, step, worker or request: settlement 2's one line on each sheet) [changed: RECHECK-SHARED 29 Nov: tree moved to the next row] |
| domain/tree | `service-takes-instruments` (`LocateService<I>::new(I)`: `Locate` is crossed per file), `instruments-composed-at-edge`, `no-local-timing` [changed: RECHECK-SHARED 29 Nov: N49] |
| domain/operators, ryoql, plan, programs | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` |
| application/screen, execute, project | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` |
| outbound/language, store, cache, corpus, scheduler | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` |
| inbound/lint, validate | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` |
| languages (nine crates) | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` |
| edges/sdk, edges/cli | `no-local-timing` holds edges/sdk and edges/cli (both binaries; the command line has no `--timings` and reads no clock: timing a run is `ryo-profile` passing a `ryo_profile` adapter) [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: was "edges/cli is outside its scope (its `--timings` view reads `std::time::Instant`, F10; the rule's description)" [changed: TIMING-SCOPE 29 Nov: owner "No, no exception": was "none of the three as engine rules" for both]; `instruments-composed-at-edge` holds them: the SDK and the default command line compose `InstrumentsOff` and never name `ryo_profile`; only the command line's opt-in the `ryo-profile` binary does (G5, G6) [changed: changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] [was: they compose the kit (`Kit::all_off()` in the product, the real tools in the metered images); G4 proves no real tool reaches a release image] | [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| benchmarks (tools/) | none: tools/profile_tools holds the out-of-process observer runner only (the real tools moved to `ryo_profile`, changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"); the lint images' plain builds are held by `instruments-composed-at-edge`, their `metered` feature is the opt-in (the allocator is not there: it is `ryo_measure::allocations::counting_allocator::value::CountingAllocator`, which the `*_metered` images install) [changed: RECHECK-SHARED 29 Nov: the allocator in ryo_measure proper] [changed: VERIFY 29 Nov: path as domain/measure/api.txt:232; was `ryo_measure::allocation::service::CountingAllocator`] |
| outbound/profile | none of 10b: outside the scope of `no-local-timing` (the one crate whose purpose is to read clocks; the entry's `include` names the engine crates, and its description says so) [changed: TIMING-SCOPE 29 Nov: owner "No, no exception": was "`no-local-timing` (an outside clock only in an adapter, here, beneath `src/outbound/instruments/adapters/`, which the entry excludes)" (LAYOUT 29 Nov)]; excluded from `instruments-composed-at-edge` and `service-takes-instruments`: it is where the real tools are defined [new: changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] |

### 10d. outbound/profile (crate number 25) [changed: GAPS 29 Nov: gap 3: the crate's spec entry, so REVIEW-CHECKLIST E2 holds; `crate-profile` and its package allowlist are in 9c]

The `nu-hex` 0.4.0 entry every outbound crate takes (PATTERN.md section 4), at the crate's path, with the params of the
fifteen others: no exposed port, no plugin, no use case implementing another crate's trait.

```toml
{ alias = "nu-hex-profile", spec = "idiomatic.arch/nu-hex", include = ["crates/outbound/idiomatic-sh-ryo-profile"], params = { exposed = [], plugins = [], implements = [], concept-implements = [], item-trait = [], domain-libraries = { variable = "domain-libraries" } }, description = "The `profile` crate inside: one outbound port, `instruments`, with one adapter per real measuring tool beneath it and a tenth, `InstrumentsOnAdapter`, every tool at once, each a thin wrapper over the port's crate-private `tools/<tool>/service.rs`; no application layer, no use case." },  # [new: GAPS 29 Nov: gap 3]  # [changed: LAYOUT 29 Nov: the port and the application service; was "one adapter of `ryo_measure::Instruments` per real measuring tool"]  # [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was "and one application service, `InstrumentsOnService`, every tool at once"]
```

CLOSED (LAYOUT 29 Nov, in the crate, not the spec): the open item was that api.txt placed the ten adapters at
`src/<tool>/service.rs` and `meter/types.rs`, as a domain crate places concepts, which nu-hex 0.4.0 does not place (concepts
only under `src/domain/`; an outside client only beneath an outbound port's `adapters/`, `client-at-adapter`, which
`no-local-timing` reads, 10b; a port needs an interface of its own). The crate's paths moved: every real tool is an adapter
of one port of its own, `instruments`, whose interface `InstrumentsPort: ryo_measure::Instruments` adds the one method
`lines` (the rows each adapter answered inherently); the all-at-once composite is an application service. Checked against
nu-hex 0.4.0 (port 0.3.4, adapter 0.4.0, application-service 0.1.2). ON-ADAPTER 29 Nov [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]: the all-at-once composite is the
tenth adapter `on/InstrumentsOnAdapter`, and each tool's code is written once in the port's crate-private `tools/<tool>/service.rs`;
no application layer (the table's namespaces, port, adapters and tools rows are the layout now; its application row is the
record).

| Part | File | Holds | Rules it meets |
|---|---|---|---|
| namespaces | `src/lib.rs`, `src/outbound.rs` | `pub mod outbound;` only, no inbound module | `outbound` template, `hollow-artifacts`, `layer-matrix` (one layer); `library-only` does NOT hold: OPEN 1 below [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was `src/application.rs` too, "application public and no inbound module", which met `library-only`] |
| port | `src/outbound/instruments.rs` | `pub mod interface; pub mod types; pub(crate) mod tools; pub(crate) mod adapters; pub mod factory;`, fixtures under `cfg(any(test, feature = "fixtures"))` | `port-module` template ("A file may carry more than its template": `pub(crate) mod tools;` is extra content) |
| port | `interface.rs` | `pub trait InstrumentsPort: ryo_measure::Instruments { fn lines(&self) -> MeterLines; }` | `kind-suffix` (`<Dir>Port`, `exposed = []`), `interface-shape` (one trait, no default body), the interface template's one method, `contract-methods` |
| port | `types.rs` | `MeterLines`, `MeterLine`, derive Clone, Debug, PartialEq, Eq | `plain-port-types`, `public-fields`, `no-inherent-impls`, `no-round-trip` |
| port | `factory.rs` | `clock()` .. `run_counters()`, `on()`, no parameter, each `-> impl InstrumentsPort` | `factory-name`, `config-in-factory` |
| tools | `tools.rs`, `tools/<tool>/service.rs` and `tools/<tool>/service.rs` (nine each) | `pub(crate) struct <Tool>Readings` and `pub(crate) fn enter`, `leave`, `lines` (`outcome` for counts); the only files naming an outside crate | no port 0.3.4 template places them: OPEN 2 below; `io-at-boundary`: OPEN 3 below [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"] |
| adapters | `adapters.rs`, `adapters/<dir>.rs`, `adapters/<dir>/adapter.rs`, `adapter_test.rs` (ten: the nine tools and `on`) | `pub(crate) struct Instruments<Dir>Adapter`, `impl InstrumentsPort` (imported from `crate::outbound::instruments::interface`) and `impl ryo_measure::Instruments`; per-thread state in a field: its tool's `<Tool>Readings`, or the nine for `InstrumentsOnAdapter`; each method calls `tools::<tool>::service` | `adapter-name`, `adapter-binding` (`core = "crate"`), `adapter-contract` (calls `fixtures::contract::check`), `adapter-scope` and `adapter-owns-no-adapter` (no adapter holds another: the composite left the adapters), `stateless-adapters` (no `static`, no `thread_local!`), `io-at-boundary` and `client-at-adapter` (outside clients only here) |
| fixtures | `fixtures.rs`, `fixtures/contract.rs`, `fixtures/fake.rs`, `fixtures/fake_test.rs` | `CASES`, `check`; `InstrumentsFake` | `core-fakes` (the fake implements its own port; `ryo_measure::Instruments` is neither a `*Port` nor a trait of this crate), `fixture-location` |
| application (record: withdrawn ON-ADAPTER 29 Nov) | `src/application/instruments_on.rs`, `service.rs`, `service_test.rs` | `InstrumentsOnService<..>` over nine `InstrumentsPort`s passed to `new` | `public-application-service`, the application-service spec (holds injected ports, constructs no adapter), `env-beside-struct` (no env: form A, profile sheet decision 3) |

`no-local-timing` as written above excluded no adapter, so the adapters' outside clients (cpu-time, tracing, crabgrind,
perf-event2, tikv-jemalloc-ctl) would have been reported wherever they sat; its entry (10b) now excludes this crate's
`src/outbound/instruments/adapters/**` only, as 10c always said ("an outside clock only in an adapter, here"). Not run: `tm
check` over a built crate (the crate is not built; the check above reads the spec and rule texts against the drafted tree,
profile sheet section 5t). [changed: TIMING-SCOPE 29 Nov: owner "No, no exception": the exclude is gone: the entry's `include` globs name the engine crates and leave this
crate out, which the description states (10b); the outside clients now sit in `tools/<tool>/service.rs`, outside every adapter, so
an adapter-only exclude would no longer have held either.]

OPEN for the tm-steward (ON-ADAPTER 29 Nov [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]; read against the released texts, not run):
1. nu-hex 0.4.0's `library-only` condition selects a root that declares `pub mod domain;` or `pub mod application;`; this
   crate's root is `pub mod outbound;` alone, so `src/inbound.rs` is required (count 1). The condition needs to read a root
   whose only public module is `outbound` too (a library of adapters with no use case).
2. port 0.3.4 places no `tools.rs` or `tools/<tool>/service.rs` and `tools/<tool>/service.rs`: it needs templates for a port's crate-private shared code (files
   `tools/{tool}.rs` and `tools/{tool}/service.rs`, `pub(crate)` items only, named in the port module beside `adapters`), so every adapter of a port can
   wrap one implementation of each tool without one adapter holding another.
3. nu-hex's `io-at-boundary` entry excludes `**/adapters/**` only; `tools/samples/service.rs` opens perf's control FIFO (`std::fs`),
   so the same change places `tools/` on the boundary (`**/tools/**` beside `**/adapters/**`).

Was (GAPS 29 Nov, OPEN for the tm-steward): api.txt placed the ten adapters at `src/<tool>/service.rs` and `meter/types.rs`;
no released version placed a crate of adapters of another crate's trait.
