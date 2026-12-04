# Build domain/relations

BEAD: ryo-fmx3.1.13.23.5.7            WORKTREE: /workspaces/ryo-build/relations
BRANCH: claude/ryo-tree-relations            PR BASE: claude/ryo-tree-profile
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-relations  (library ryo_relations)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.7 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.8 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.16.13 | row 3's regression (relations made general), not restored here | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The relation catalog: which relations exist (78), their columns, what each column holds, how each relation's rows come
   about
(its form, extent, size, keys, scope), down to the typed cells its rows are written in. It is pure data and compile-time
code and runs nothing. Four concepts behind interfaces (`Catalog`, `Description`, `Terms`, `Cells`) and one contract
(`RowWriter`, the typed row sink a language writes); a crate-private concept `form/` holds the form, key and extent
   code.
Callers (every language, outbound/language, plan, programs, ryoql, screen, execute, project, lint, validate)
hold the four field-less unit services (`CatalogService`, `DescriptionService`, `TermsService`, `CellsService`, built by
`Default`) as generic parameters, composed at the edges. Nothing is handed in through `new`, and it takes no measuring
   kit.

Names used on this page: `$SHEETS` = `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts` (the contracts
   folder),
`$E` = `/workspaces/ryo-poc-evidence/next` (the evidence repository). Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision; read them with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`. In the tables below `relations/` means
`crates/ryo/crates/relations/src/domain/` and `values/` means `crates/ryo/crates/values/src/domain/` at that revision.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 542 public lines (470 USE CASES, 48 PORTS, 24 FACTORIES), then NO LONGER PUBLIC with its 31 `SURFACE private` lines and 3 dropped lines |
| moves.tsv | every file or range to move, from where, and how it changes (494 rows) |
| tests.tsv | every test that must pass (124 rows) |
| sheet.md | the evidence: 5b (changed lines), 5c (lines kept for speed), 5d (restored from main), 5f (no `Option`), 5g (domain pattern), 5t (Tastemaker and the Files tree), 5L (leaks), 6 (proof), 7 (perf gains), 8 (benchmarks), 9 (checks), 10 (decisions), Profiling |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), what you may touch (section 7), the lint settings, the PR stack |

| Dependency kind | Crates |
|---|---|
| Ryo crates imported | `idiomatic-sh-ryo-table`, `idiomatic-sh-ryo-tree` (generated stubs, BUILD.md section 3 step 3) |
| Outside crates | `strum` =0.27.2 with `derive` (build 139's workspace pin) |
| Dev | `dhat` =0.3.3 (the allocation test, build 139's counter), `idiomatic-sh-ryo-table` with `fixtures`, `divan` =0.1.21 |

Decisions this build follows (spec.md section 10; DECISIONS.md section 4):

- DECISIONS.md 4.1 (sheet decision 1): the 12 layout words and `NameText` move down; `Symbol`, `NO_SYMBOL`, `TextHash`,
  `Rows`, `RowWriter` stay.
- DECISIONS.md 4.2 (sheet decision 2): form, extent, size, keys stay here; `is_key` derived from the form, never `KEYS`.
- DECISIONS.md 4.3 (sheet decision 4): restore `capability_relation` and `is_declaring` from main with the round-trip
  row.
- DECISIONS.md 4.8 (sheet decision 8, owner D2): the two one-language relations leave the catalog: 78 relations, 12 key
  columns, 74 filled; no item, arm or mod line of theirs is written here.
- DECISIONS.md 4.9 (sheet decision 9): `columns` answers `&'static [Column]`.
- Decision 10 closes membership through the orphan rules. Each admitted item supplies its array conversion.
  Generic callers repeat `where CatalogMembership: From<[T; 0]>`.
- DECISIONS.md 4.11 (sheet decision 11): no `as` in `number_of`, `Term::number`, `unknown_symbol`, `declared_terms`.
- mechanisms.md M8: `Relation` values are resolved at each worker's binding, as build 139.
- describe is dropped: the moves.tsv, tests.tsv and api.txt lines marked `dropped` are the instruction.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exit 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`, clippy `-D warnings` (section 5) | Builder (against stubs) |
| S2 | public interface equals api.txt | prints nothing (542 public lines) | rustdoc JSON through `domain/relations/catalog_diff.py` (section 5) | Builder (against stubs) |
| S3 | every tests.tsv test passes | the 124 rows, nextest with `--features fixtures` and doc tests, all pass, none ignored; against stubs a stub `todo!()` failure is listed STUB-GAP | section 5 | Builder; Integrator for the full run at join |
| S4 | checklist A to N | every applicable line PASS | section 4 | Builder and Integrator per row |
| S5 | findings identical to build 139 | identical on the 12 workloads and the identity step of `short-check.sh` (BUILD.md section 2, "Same answers") | `bash $E/build/ports/short-check.sh <rev>` | Integrator after the domain layer joins, gate |
| S6 | instructions in ryo_relations (G1) | no more than +0.2% against build 139 when the crate is at least 1% of build 139's total on that bench; below that floor it is judged inside the total (gate-nocopy.md:13, :68); Callgrind exclusive Ir by crate on fastapi, dagster, hono, ripgrep, root, median of 3 passes | `PRICE_BY_CRATE=1` (section 5) | Integrator, gate |
| S7 | program total instructions (G1) | no more than +0.2% on the `totals` line of both traces, same five workloads (gate-nocopy.md:13, step 4) | same run | Integrator, gate |
| S8 | allocator calls (G3) | no more than build 139 +0.5% per workload (gate-nocopy.md:15, :94) | `price-malloc-calls.py` | Integrator, gate |
| S9 | bar cells: peak heap at one and ten workers on the eight benches and the Tastemaker replay | `median(new) <= median(b139) x (1 + NF)` per cell (gate-outcome.md:40-41); values and floors in the table below | gate-window.py, three passes per arm in one quiet window | gate (bead .27) |
| S10 | no run-time cost added | ordered borrowed scans (up to 78 names or one relation’s columns); misses and hits allocate nothing; `columns(..)` a static slice (zero allocations per project row, two at build 139); `columns_answer_a_static_slice` passes; G1 and G3 hold | `cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures` | Integrator at join |
| S11 | per-step landing gate | n/a: the crate has no per-step point | n/a | n/a |
| S12 | upgrades.md §7 | benchmarks rewrites I001 over the general catalog, same 587 findings | 413 M finishing Ir, 0.22 s on fastapi, fastapi/dagster CPU beyond noise | gate |

A miss on any performance row is a perf bead on this crate.

Peak cells this crate answers for (gate-outcome.md table :171-226 for the build 139 values, "Noise floors measured"
   :279-345
for NF; build 139 is re-measured in the gate's window, these figures are for orientation):

| Bench | Heap, one worker (heap1) | NF | Heap, ten workers (heap10) | NF |
|---|---|---|---|---|
| fastapi | 240.0 MiB | 0.00% | 704.8 MiB | 0.52% |
| Django | 386.1 MiB | 0.00% | 1,411.6 MiB | 1.18% |
| pandas | 361.3 MiB | 0.00% | 1,337.6 MiB | 0.07% |
| dagster | 419.3 MiB | 0.00% | 1,492.5 MiB | 0.19% |
| hono | 94.2 MiB | 0.00% | 305.9 MiB | 1.98% |
| vite | 97.6 MiB | 0.00% | 330.8 MiB | 1.24% |
| ripgrep | 95.5 MiB | 0.00% | 285.4 MiB | 1.50% |
| clap | 67.9 MiB | 0.00% | 249.5 MiB | 0.20% |
| Tastemaker replay (`tm --tm-batch`) | floor only | measured before the gate (gate-outcome.md:124-126) | floor only | same |

Rule for every cell: no cell worse than build 139 beyond that cell's measured noise floor; build 139 re-measured in
   the same
window, medians of three passes, NF from nf139 (gate-outcome.md:40-55). An expected improvement that does not show is
   OWED.

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row for `Cargo.toml`, signature):
   - `[package]` name `idiomatic-sh-ryo-relations`; `[lib]` name `ryo_relations`; an empty `[workspace]` table while you
     build against the stubs, build 139's lock beside it, resolved offline.
   - `[dependencies]`: `idiomatic-sh-ryo-table`, `idiomatic-sh-ryo-tree` (paths into the stub workspace), `strum`
     (=0.27.2, features `derive`). Nothing else.
   - `[dev-dependencies]`: `idiomatic-sh-ryo-relations = { path = ".", features = ["fixtures"] }` (as build 139);
     `dhat = "=0.3.3"` (the allocation test's counter, build 139's; no `idiomatic-sh-ryo-measure`); dev `trybuild = "=1.0.120"`;
     `idiomatic-sh-ryo-table` with `features = ["fixtures"]` (the `CountingStore` the 79 item tests write through and
     read back; the stubs carry the feature, checks/stub-workspace.py FIXTURES); `divan = "=0.1.21"`.
   - `[features]`: `fixtures = ["idiomatic-sh-ryo-table/fixtures"]` only (test-only: the row_writer fixture `Written`,
     which writes through ryo_table's `CountingStore`, the contract cases, `cases.rs`; listed by `test-only-features`).
     No other feature.
   - `[[test]] name = "allocations"` (path `tests/allocations.rs`); `[[bench]] name = "performance"`, `harness = false`.
   The src tree to create (sheet.md 5t; each directory's module file `<dir>.rs` beside it holds `mod` lines only):

   ```text
   crates/ryo/crates/domain/idiomatic-sh-ryo-relations/
   ├── Cargo.toml                             # manifest: table, tree, strum; dev dhat, table fixtures, divan
   ├── README.md                              # unchanged from build 139
   ├── LICENSE                                # symlink to ../../../../../LICENSE
   ├── benches/                               # benchmarks only, never in the product
   │   └── performance.rs                     # divan, harness = false: one bench per method (item 7)
   ├── tests/                                 # tests that need their own process or the compiler
   │   ├── allocations.rs                     # dhat::Alloc as #[global_allocator]; one test alone
   │   ├── compile_fail.rs                    # trybuild integration driver for the seal case
   │   └── ui/                                # compile-fail tests
   │       └── fail_relation_defined_by_a_language.{rs,stderr}   # the seal's compile-fail test
   └── src/                                   # the crate's code, by concept
       ├── lib.rs                             # concept mod lines (`mod form;` crate-private); flat pub use; 78 item re-exports
       ├── cases.rs                           # the case harness every carried test names (cfg(test, fixtures))
       ├── catalog.rs                         # mod lines of catalog/
       ├── catalog/<value>/value.rs  # folder, name_ref: private representation and conversions
       ├── catalog/                           # what a query and a plan read of each relation
       │   ├── interface.rs                   # Catalog (19 methods)
       │   ├── service.rs                     # CatalogService; each_relation! and the private list macros (about 340 lines)
       │   ├── service_test.rs                # the catalog rows (14) and the restated check rows
       │   ├── types.rs                       # Relation, Column, Class, FactForm, .. TreeReading, Folder, NameRef (about 350 lines)
       │   ├── constants.rs                   # BOOLEAN .. UNPARSED: the 20 words, private
       │   ├── collections.rs                 # pub mod relations;
       │   ├── collections/relations.rs       # one mod line per item (78)
       │   └── collections/relations/         # the collection: one sealed item per relation
       │       ├── interface.rs               # RelationsItem and its opaque CatalogMembership
       │       ├── <module>.rs                # 78 item module files
       │       └── <module>/{item.rs, item_test.rs, constants.rs}   # 78 item directories: declaration, its test, its words
       ├── form.rs                            # pub(crate) mod interface; pub(crate) mod service;
       ├── form/{interface.rs, service.rs}    # crate-private: Form, FormService, relation_row!, tree_reading (about 370 lines)
       ├── description.rs                     # mod lines of description/
       ├── description/{interface.rs, service.rs, service_test.rs, types.rs}   # Description (9 methods), the shared names
       ├── terms.rs                           # mod lines of terms/
       ├── terms/<value>/value.rs  # reason_name, unknown_reason, symbol: private representation and conversions
       ├── terms/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # Terms (handle Term), NO_SYMBOL
       ├── cells.rs                           # mod lines of cells/
       ├── cells/<value>/value.rs  # file_id, integer, node_id, place_number, text_hash, worker_number: private representation and conversions
       ├── cells/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # Cells, the typed cells
       ├── row_writer.rs                      # mod lines; #[cfg(feature = "fixtures")] pub mod fixtures;
       ├── row_writer/<value>/value.rs  # report_text, row_kind: private representation and conversions
       └── row_writer/{interface.rs, types.rs, constants.rs, fixtures.rs, fixtures/contract.rs}   # RowWriter, Rows<Row>, Written
   ```

   Each value directory has a sibling module file declaring its value module. The types files re-export the
   opaque values. The 26 value and module destinations are listed individually in moves.tsv.

   The 78 items (`<module>`): analyzed_source annotates annotation_evaluation assigns attribute_path binding_event
   binding_read binding_resolution binding_shadow binding_use brace_format_field brace_format_parse bytes_literal
   call_argument comment compiler_feature constant_key decorates defines directive embedded_expression entry
   expression_shape expression_type file_package filesystem_executable filesystem_file filesystem_line_count
   filesystem_read_failure flow_block flow_edge flow_member flow_step format_field format_parse format_specification
   function function_terminal identifier implicit_symbol inherits interpolated_string_literal language_target
   literal_expression_parse literal_properties lookup_scope manifest_diagnostic mapping module_identity numeric_literal
   package_dependency parameter pattern_child pattern_parse pattern_syntax project_namespace_membership prose
   qualified_name raw_format_field raw_format_segment reference resolves scope semantic_child semantic_syntax
   sequence_element source_dependency source_location standard_library_import static_call static_import string_literal
   syntax_child syntax_error syntax_tree token_link visibility workspace_member.
   No `errors.rs` (every lookup is total), opaque values with reciprocal From implementations, no `item-trait`. No
   file over 400 lines.

2. MOVE THE CODE (moves.tsv, 494 rows)
   Counts by kind: 49 left-behind, 104 path-only, 3 restored-main, 161 rewritten, 177 signature.

   `catalog/collections/relations/` (the 78 items: 312 rows, plus `interface.rs`)

   | Source (2a207464c) | Destination (under src/catalog/collections/relations/) | Kind (rows) | What changes |
   |---|---|---|---|
   | relations/relations/collections/relations/<module>.rs | <module>.rs | path-only (78) | the item's module file |
   | .../<module>/item.rs | <module>/item.rs | rewritten (78) | implement From<[Item; 0]> for CatalogMembership, retaining each declaration and its listed doc edits |
   | .../<module>/item_test.rs | <module>/item_test.rs | signature (78) | writes `words(row)` through `TableWrite::row` (ryo_table's fixture `CountingStore`) and compares each cell through `TableRead::cell` (was `[Bits; N]`) |
   | .../<module>/constants.rs | <module>/constants.rs | signature (76), rewritten (2: binding_resolution, format_specification) | `name`, `column_name` `pub(crate)`; `summary()` dropped (describe is dropped); doc examples restated to the Catalog methods |
   | .../collections/relations/interface.rs | interface.rs | rewritten | opaque CatalogMembership; RelationsItem requires its array conversion and keeps the associated declarations in api.txt |

   `catalog/` (31 more rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | catalog.rs, catalog/collections.rs | rewritten (2) | mod lines; `pub mod relations;` |
   | 2a207464c:relations/relations/collections/relations.rs | catalog/collections/relations.rs | rewritten | one mod line per item |
   | (new) | catalog/interface.rs | rewritten | `pub trait Catalog`, 19 methods (`tree_reading` included) |
   | (new) | catalog/service.rs | rewritten | `pub struct CatalogService;` (Clone + Copy + Default, no field), `impl Catalog`: `fact_form`, `scope_of`, `key_columns`, `is_key`, `effective_extent`, `covers_own_tree_for`, `tree_reading` each `#[inline]` and answered by `FormService`; the other twelve from the rows moved here |
   | relations/relations/service.rs:1-33 | catalog/service.rs | rewritten | imports |
   | relations/relations/service.rs:35-162 | catalog/service.rs | signature | `name`, `columns` (`&'static [Column]`, a private per-item slice; decision 9), `column_name`, `kind`, `kinds`, `relation_of` |
   | relations/relations/service.rs:183-210 | catalog/service.rs | signature | `all`, `relation_named -> RelationLookup`, `kind_column -> KindColumn`, `column_named -> ColumnLookup` (no Option) |
   | relations/relations/service.rs:241-249 | catalog/service.rs | rewritten | `number_of -> ryo_table::Count`; its const form private; no `#[expect]` and no `as`: one `match` of positions generated by the `each_relation!` callback with a recursive `@count` rule (decision 11) |
   | relations/catalog/service.rs:1-131,142-168 | catalog/service.rs | rewritten | `each_relation!` (`#[macro_export]`, public); `relation_names!` `#[macro_export]` `#[doc(hidden)]`, public (every `each_relation!(cb)` expands it in the caller's crate); `optional_relations!`, `kept_relations!` private; L27 and L69 drop (the two relations that leave) |
   | values/hosted/service.rs:6-14 | catalog/service.rs | signature | `kind_of(HostKind) -> CellKind` becomes `Catalog::host_cell_kind` |
   | relations/relations/service_test.rs | catalog/service_test.rs | rewritten | its eight rows split: catalog six, description one, cells one |
   | relations/catalog/service_test.rs | catalog/service_test.rs | signature | the 14 rows, calls through `CatalogService` |
   | relations/relations/types.rs:197-216 | catalog/types.rs | path-only | `Class` |
   | relations/relations/types.rs:235-273 | catalog/types.rs | signature | `Relation` and `Column` expansions; the RowWriter bundle moves to row_writer/interface.rs |
   | relations/relations/types.rs:303-312, :334-350, :408-427, :454-492 | catalog/types.rs | path-only (4) | `Provenance`; `RelationDeclaring`, `ColumnKeyness`; `FilledKey` (doc "which column identifies a row"); `NodeExtent`, `RelationSize` |
   | relations/relations/types.rs:389-406 | catalog/types.rs | signature | `FactForm::NodeTable(NodeExtent)` and `Filled { key: FilledKey, size: RelationSize }` (no Option) |
   | relations/catalog/types.rs:1-43, :45-60 | catalog/types.rs | path-only (2) | `RowScope`, `RelationNotes`; `OptionalCapability` |
   | relations/labels/types.rs | catalog/types.rs | signature | `Folder`, `NameRef`, their `Display`, `Folder`'s `AsRef<Path>`; their `Deref` to a bare `str` is not carried (a caller uses From); `Holds` dropped |
   | (new) | catalog/types.rs | rewritten | `ColumnLookup`, `RelationLookup`, `KindColumn`, `RelationPromise`, `Expansions`, `TreeCoverage`, `TreeColumn<C>`, `TreeReading { Nodes, Edges, Places, TokenLinks, Filled }` |
   | relations/relations/constants.rs:20-93 | catalog/constants.rs | signature | the column and relation words as `NameRef<'static>`; `CONTEXT`, `NUMBER`, `PARENT`, `SOURCE`, `SYNTAX_ERRORS`, `UNPARSED` public (moved callers name them), the rest private |
   | relations/relations/constants.rs:118-175 | catalog/constants.rs | rewritten | `BOOLEAN` .. `IMPORT` as `NameRef<'static>`; private; doc wording without one-ecosystem names |

   `form/` (crate-private, 7 rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | form.rs | rewritten | `pub(crate) mod interface; pub(crate) mod service;` |
   | (new) | form/interface.rs | rewritten | `pub(crate) trait Form` with `fact_form`, `scope_of`, `key_columns`, `is_key`, `effective_extent`, `covers_own_tree_for`, `tree_reading`, each with the signature of the `Catalog` method of the same name |
   | (new) | form/service.rs | rewritten | `pub(crate) struct FormService;` (Clone + Copy + Default) and `impl Form`; `tree_reading` is one `match` over `Relation`: SyntaxTree, SemanticSyntax -> Nodes; SyntaxChild, SemanticChild -> Edges; SourceLocation -> Places; TokenLink -> TokenLinks; every other -> Filled |
   | relations/relations/service.rs:327-351 | form/service.rs | rewritten | `is_key` derived from `FORM`: Key iff `Filled(Unique(column))` or a `NodeTable(Own)` column mapping to `NodeColumn::Id`; never from `KEYS`; 12 key columns (L340 drop: the arm of a relation that left, decision 8) |
   | relations/catalog/service.rs:170-308 | form/service.rs | signature | `scope_of`, `fact_form` (answers extent and size), `key_columns`; `node_extent` and `relation_size` removed |
   | relations/catalog/service.rs:310-364 | form/service.rs | rewritten | `effective_extent(NodeExtent, Expansions)` total; `covers_own_tree_for(Relation, Expansions) -> TreeCoverage` |
   | relations/catalog/types.rs:62-185 | form/service.rs | signature | `relation_row!` (private); the 78 declaration macros it is handed stay `#[macro_export]` `#[doc(hidden)]` and public (`ryo_relations::<relation>!`, expanded by path by the language's generated code); words through `CellsService::to_bits` into `[CellWord; N]`; columns a static slice; `NODE_COLUMNS` as `TreeColumn`; `FORM` carries extent and size (`EXTENT`, `SIZE` consts removed) |

   `description/` (15 rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | description.rs, description/interface.rs | rewritten (2) | mod lines; `pub trait Description`, 9 methods (`summary` dropped) |
   | (new) | description/service.rs | rewritten | `DescriptionService` (Clone + Copy + Default, no field) |
   | relations/relations/constants.rs:7-18 | description/service.rs | signature | `Description::kind_name(&self, CellKind) -> NameRef<'static>` |
   | relations/relations/service.rs:35-162 | description/service.rs | signature | `folder_of`, `class_of`, `provenance_of` (const form private), `promise_of` (was `optional_capability -> Option`); `summary` and `Holds` dropped |
   | relations/relations/service.rs:164-172 | description/service.rs | path-only | `capability!` |
   | f4ae3bd802:relations/relations/service.rs:176-191 | description/service.rs | restored-main | `capability_relation(OptionalCapability) -> Relation`; a Description method, its const form private (decision 4) |
   | f4ae3bd802:relations/relations/service.rs:199-210 | description/service.rs | restored-main | `is_declaring(Relation) -> RelationDeclaring`; a Description method (decision 4) |
   | relations/relations/service.rs:297-325 | description/service.rs | signature | `Description::vocabulary_of` |
   | relations/catalog/service.rs:170-308 | description/service.rs | signature | `Description::needs_notes` |
   | f4ae3bd802:relations/relations/service_test.rs:114-119,174-232 | description/service_test.rs | restored-main | the capability round-trip row and `optional_promises_are_closed` counts all 41 optional pairs plus one independent baseline sentinel (42) |
   | values/descriptions/types.rs:124-176 | description/types.rs | path-only | `LanguageName`, `RelationName`, `KindWord`, `FieldWord`, `FixedName`, `KindVocabulary`, `KindVocabularies` |
   | values/hosted/types.rs:1-23 | description/types.rs | rewritten | `HostedRelation { name: HostRelationName, columns: Vec<HostedColumn { name, kind }> }`: values' form and the SDK's `HostDeclaration` folded into one; `HostedRelation` and `HostedColumn` derive Clone, Debug, PartialEq, Eq (build 139) |
   | values/hosted/types.rs:53-66 | description/types.rs | path-only | `HostColumnName`, `HostKind` |
   | 2a207464c:sdk/src/domain/host/types.rs:13-21 | description/types.rs | path-only | `HostRelationName` and its Display; the SDK names ryo_relations' |

Each opaque value lives in its concept’s snake-case value directory, with its payload and constructors in value.rs.
The concept’s types.rs re-exports the value at its listed path. Integer constants use from_le_bytes and borrowed
text constants use literal. Runtime callers use From in each direction.
Opaque integer and text values use reciprocal From conversions. Const integer constructors preserve all bits.
Text literal constructors validate UTF-8 during const evaluation. Private const helpers work on raw representations
inside the defining module. Table and tree values use their listed conversions. The six term sets keep their
declaration order, EnumCount, static text conversions and IntoEnumIterator. Their private tag decoders return a miss
past the last variant. Term::number and Term::text preserve the declared ordinal and spelling.

   `terms/` (27 rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | terms.rs, terms/interface.rs | rewritten (2) | mod lines; `pub trait Terms`, 8 methods |
   | relations/terms/types.rs:53-63 | terms/interface.rs | signature | `Term`, the handle of Terms: `BLOCK`, `number(self) -> ryo_tree::ChildOrdinal`, `text(self) -> NameText<'static>` |
   | relations/terms/service.rs | terms/service.rs | rewritten | `TermsService` implements Terms: `term_symbol`, `is_term`, `declared_terms -> impl Iterator<Item = DeclaredTerm>`, `words_of`, `owner_of`, `unknown_symbol` (const forms private); `term_text` + `unknown_reason` become `symbol_meaning(Symbol) -> SymbolMeaning`, `#[inline]`; the `#![allow(clippy::as_conversions)]` goes and no `as` is written: `term!` generates `number` as one `match` from the set's variants in order, `unknown_symbol` widens with `u32::from_le_bytes([raw_reason, 0, 0, 0])`, `declared_terms` numbers by `(first..).zip(words)` (decision 11) |
   | relations/answers/service.rs:9-20 | terms/service.rs | signature | `Terms::reason_name` |
   | relations/terms/service_test.rs; relations/answers/service_test.rs | terms/service_test.rs | signature (2) | the 8 rows through `TermsService`; the answers row joins them |
   | relations/relations/types.rs:324-332 | terms/types.rs | path-only | `Optionality` |
   | relations/terms/types.rs:1-51, :65-76 | terms/types.rs | rewritten (2) | `WordBlock`, `Vocabulary`, `UnknownReason`, `UnknownName`, `ReasonName`; `Wordness`, `Symbol` |
   | relations/answers/types.rs | terms/types.rs | path-only | `AbsenceCause` |
   | relations/{declaration_kind,dependency_kind,dependency_origin,mapping_kind,parameter_kind}/types.rs | terms/types.rs | rewritten (5) | ordered iteration, private tag decoding and fixed term numbers and text |
   | relations/value_kind/types.rs | terms/types.rs | rewritten | the same private decoder, term text and public iterator for ValueKind |
   | (new) | terms/types.rs | rewritten | `SymbolMeaning`, `DeclaredTerm` |
   | relations/relations/constants.rs:111-112 | terms/constants.rs | path-only | `NO_SYMBOL` |
   | relations/terms/constants.rs; relations/answers/constants.rs | terms/constants.rs | path-only (2) | private term constants (`NameText` from ryo_table); the reason names, private |

   `cells/` (32 rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | cells.rs, cells/interface.rs | rewritten (2) | mod lines; `pub trait Cells`, 7 methods |
   | (new) | cells/service.rs | rewritten | `CellsService` (Clone + Copy + Default, no field) |
   | relations/relations/service.rs:212-236 | cells/service.rs | signature | `node_id`, `node_file`, `node_position`, `diagnostic_id` (`ChildOrdinal` from ryo_tree) |
   | relations/relations/service.rs:251-295 | cells/service.rs | signature | `to_bits -> CellWord`, `from_bits(CellKind, CellWord)`, `location(ByteSpan)`; `#[inline]`, per cell |
   | (new) | cells/service_test.rs | rewritten | `values_survive_their_bits` and the cell cases |
   | relations/relations/types.rs:1-7 | cells/types.rs | rewritten | imports; each concept file imports what it names |
   | relations/relations/types.rs:9-17, :73-79, :84-96, :101-156, :158-164, :175-195, :314-322, :380-387 | cells/types.rs | rewritten (8) | `Integer` and its `Display`; `TextHash`, `WorkerNumber`; `Origin`, `PlaceNumber`; `NamePlace`, `Name` with its hand-written `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash` by the hash alone; `FileId`, `NodeId`; `Value` (variant `Span(ByteSpan)`) and its sixteen-byte assertion; `Flag`; `Locatedness` |
   | relations/relations/constants.rs:95-102 | cells/types.rs | path-only | Display for `Flag` |
   | relations/relations/types.rs:81-82 | cells/constants.rs | path-only | `CROSS_FILE`, public (the language's moved symbol table reads it) |
   | relations/relations/types.rs:98-99 | cells/constants.rs | signature | `CROSS_PLACE: PlaceNumber` (was u32), public (read as `u32::from(CROSS_PLACE)`) |
   | relations/relations/constants.rs:104-106 | cells/constants.rs | signature | `DIAGNOSTIC_BASE: ryo_tree::ChildOrdinal` (was u32), public (execute's refusal names it) |
   | relations/relations/constants.rs:114-116 | cells/constants.rs | path-only | `NO_FILE` |

   `row_writer/` (the contract, 12 rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | row_writer.rs | rewritten | mod lines; `#[cfg(feature = "fixtures")] pub mod fixtures;` |
   | relations/relations/types.rs:235-271 | row_writer/interface.rs | rewritten | the RowWriter bundle (macro-generated trait and blanket impl) as its own expansion |
   | relations/relations/types.rs:275-288 | row_writer/interface.rs | path-only | `Rows<Row>`, the handle of RowWriter |
   | relations/relations/types.rs:290-301, :352-354 | row_writer/types.rs | rewritten (2) | `Missing`, `RowKind`; `ReportText` |
   | relations/relations/constants.rs:189-190 | row_writer/constants.rs | signature | `UNLOCATED: ReportText<'static>` |
   | (new) | row_writer/fixtures.rs | rewritten | `Written` (fixtures feature): a `RowWriter` over ryo_table's fixture `CountingStore`, one store table per relation written; each `Rows::write` hands `RelationsItem::words(row)` (a `[CellWord; N]` on the stack) to the relation's store writer (`TableWrite::row`); `Written::read(relation)` finishes that writer and lends the store's reader (`Tables::read`; `TableRead::rows`, `cell`, `column`); `partial`/`partial_at` keep each report once; no list of rows or cells (as outbound/language's `contract::Collect`) |
   | (new) | row_writer/fixtures/contract.rs | rewritten | preserve writes across partial and partial_at; assert relation, reason, kind and file exactly once for Missing::Any, Missing::Kind and two distinct project files; every RowWriter runs these cases (outbound/language's filler writer among them) |

   Crate root and tests (9 rows)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | (new) | src/lib.rs | rewritten | concept mod lines; flat pub use; 78 `pub use ... ::<module>::item as <module>` |
   | 2a207464c:relations/src/cases.rs | src/cases.rs | path-only | the case harness every carried test names (`crate::cases`); `cfg(test, fixtures)` as today |
   | 2a207464c:relations/Cargo.toml | Cargo.toml | signature | as item 1 |
   | relations/README.md; relations/LICENSE | README.md; LICENSE | path-only; rewritten | copy README; link LICENSE to ../../../../../LICENSE |
   | (new runner); language/tests/ui/fail_relation_defined_by_a_language.rs | tests/compile_fail.rs; tests/ui/ | rewritten | copy seal_case.rs to the UI input; run trybuild with five CellWords and static slice; snapshot only the missing membership conversion |
   | 2a207464c:language/tests/ui/fail_relation_defined_by_a_language.stderr | tests/ui/ | rewritten | only the missing From<[Local; 0]> error |
   | (new) | tests/allocations.rs | rewritten | `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;`, one test alone: `columns_answer_a_static_slice`, reading `dhat::HeapStats::get().total_blocks` under `dhat::Profiler::builder().testing().build()` |

   The unreferenced baseline_relations macro at catalog/service.rs:132-141 is omitted.

   LEFT BEHIND (49 rows; none of it is written here)

   | Source (2a207464c) | Where it goes and why |
   |---|---|
   | relations/relations/types.rs:26,30-39, :56 | `Offset`, `Position` and one more layout word to domain/table |
   | relations/relations/types.rs:49-51 | `Bits`: the same concept as `ryo_table::CellWord`, which replaces it everywhere |
   | relations/relations/types.rs:61-63, :69-71 | to outbound/language (decision 5) |
   | relations/relations/types.rs:65-67 | no caller at the tip; its concept is the store's private packed form (decision 5) |
   | relations/relations/types.rs:356-368 | `FactColumn`, `ColumnsView`: layout, replaced by `ryo_table::Tables::Reader` |
   | relations/relations/types.rs:374 | `FieldId` (folded into `ryo_tree::FieldCode`), `PropertyId`: to domain/tree |
   | relations/relations/service.rs:176-181 | the tip's empty `capability_lookups`, replaced by main's body |
   | relations/elements/types.rs:1-4 | to domain/tree |
   | relations/kinds/service.rs, service_test.rs (2) | `kinds!` and its test to outbound/language (decision 5) |
   | relations/relations/fixtures.rs | its wrappers are Catalog/Cells methods now; the fixtures feature holds row_writer/fixtures.rs |
   | the two one-language relation items, moves.tsv rows 243-246 and 279-282 (8) | each leaves the catalog for the one language that fills it (checks/leaks.py) |
   | relations/src/lib.rs | replaced by the new lib.rs |
   | the nu-hex module files (15): domain.rs, domain/{relations, relations/collections, catalog, terms, answers, elements, kinds, labels, declaration_kind, dependency_kind, dependency_origin, mapping_kind, parameter_kind, value_kind}.rs | replaced by the concept module files (no-hex-folders) |
   | values/hosted.rs, hosted/constants.rs, hosted/service_test.rs, hosted/service.rs:17-81 (4) | the hosted declaration's identity (`IDENTITY_TAG`, `identity`, `HostIdentity`): a request's identity is the kept cache's `KeyWriter` |
   | values/hosted/types.rs:25-27, :40-42, :44-51 (3) | `ColumnLabel`, `HostName`, `HostColumn`: hosted-declaration words no use case or port names |
   | values/hosted/types.rs:29-38, :68-71 (2) | `HostRelation`, `HostRow`: defined anew by inbound/lint/api.txt:70-71 |
   | values/hosted/types.rs:73-75, :77-79 (2) | `HostIdentity`, `HostIdentityText`: the kept cache's `KeyWriter` |

   Also leaving with them: to table `Offset, Position, Half, Count, Span, CellKind, NameText, NO_SPAN` (domain/table's
   moves.tsv carries constants.rs:180-184; `src/lib.rs` writes `pub use ryo_table::NO_SPAN`); to tree
   `Extent, KindBits, Flags, FieldId, PropertyId, NodeColumn, ChildOrdinal, TOKEN, NO_FIELD, IMPLIED, KIND_LIMIT`; to
   language `Bytes, NameNote, kinds!`; gone: `Bits (CellWord), Words, FactColumn, ColumnsView`, the old fixtures.rs.

3. MATCH THE INTERFACE (api.txt, 542 public lines)

   | Section | Lines | What |
   |---|---|---|
   | USE CASES | 470 | traits `Catalog` (19 methods), `Description` (9), `Terms` (8), `Cells` (7); the types they reach (`Relation`, `Column`, `FactForm`, the lookups, the typed cells, the vocabularies, the shared names, `HostedRelation` and `HostedColumn` deriving Clone, Debug, PartialEq, Eq) with their `[derives: ..]` and the hand-written impls (`Display` of `Integer`, `Flag`, `Folder`, `NameRef`, `HostRelationName`; `AsRef<Path>` of `Folder`; `Name`'s equality, order and hash by its hash, `[hand-written]`); `each_relation!`, `relation_names!` and the 78 `<relation>!` (the last two `#[doc(hidden)]`); the constants `CONTEXT`, `NUMBER`, `PARENT`, `SOURCE`, `SYNTAX_ERRORS`, `UNPARSED`, `DIAGNOSTIC_BASE`, `CROSS_FILE`, `CROSS_PLACE`; `pub use ryo_table::NO_SPAN`; the 78 item modules re-exported as `<module>`; flat root re-exports |
   | PORTS | 48 | `RelationsItem` (its associated types and consts) and its opaque `CatalogMembership`, `TreeColumn<C>`, `Term` (`BLOCK`, `number`, `text`) and its six closed sets, `RowWriter`, `Rows<Row>` (`write`, `partial`, `partial_at`), `Missing`, `RowKind` |
   | FACTORIES | 24 | `CatalogService`, `DescriptionService`, `TermsService`, `CellsService`, each with its trait impl, Clone, Copy, Default and root re-export |

   Must NOT be public (pub(crate); the 31 `SURFACE private` lines): the 14 other name constants (`BOOLEAN`, `CATALOG`,
   `FLOAT`, `IMPORT`, `INTERPRETER`, `KIND`, `LOWERED`, `ORIGIN`, `PACKAGE`, `RAISED`, `REFERENCE`, `REPLACEMENT`,
   `TAG`, `TARGET`) and their re-exports, the three collection macros ( `kept_relations!`,
   `optional_relations!`, `relation_row!`); the whole crate-private concept `form/`. Dropped (not built):
   `Description::summary`, `Holds`, each item's `summary()`. Test support behind `fixtures` (`cases.rs`,
   `row_writer::fixtures`) is not counted as surface. Every lookup is total; no public call answers `Option`
   (`RelationLookup`, `ColumnLookup`, `KindColumn`, `RelationPromise`, `SymbolMeaning`; extent and size ride in
   `FactForm`). No public free function: each is a method.

4. WIRE ITS DEPENDENCIES

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `CatalogService::default()` | nothing (field-less unit, Clone + Copy) | the edges compose it; callers hold `R: Catalog` |
   | `DescriptionService::default()` | nothing | the edges; callers hold `D: Description` (screen's `class_of`, project's `needs_notes`) |
   | `TermsService::default()` | nothing | the edges; callers hold `T: Terms` (execute, screen, languages) |
   | `CellsService::default()` | nothing | the edges; callers hold `C: Cells` (languages, outbound/language, execute) |

   No `I: Instruments` anywhere (see Measuring below). Catalog users and per-file writers are generic. The project
   entry takes an erased writer and dispatches once per project row.
   Never built by the crate itself: a store, a scheduler, a clock, another crate's service, a global or `static`
   mutable, a singleton, an allocation on a row path. Rows go out only through the `RowWriter` a caller lends.
   No flags: no cargo feature except the test-only `fixtures` (row_writer `Written`, contract cases, `cases.rs`), no
   environment read, no mode or boolean argument that picks an algorithm, no `cfg` switch outside tests and `fixtures`.
   Build 139's `includes_expansions: bool` is the named `Expansions { Included, Excluded }`; `covers_own_tree_for`
   answers `TreeCoverage` in place of `bool`. spec.md section 9: no row F1-F17 names domain/relations; its `row_writer`
   fixtures and `cases.rs` under `cfg(test, fixtures)` are kept as the standard test-only pattern (spec.md section 9
   section 3, F15). Swappable parts: none (every call answers one catalog element).
   Measuring: no point in this crate; the callers place the points (`declared_terms` and `words_of` are named at their
   callers' points: application/execute/spec.md section 9,
   domain/programs/spec.md section 9). Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 124 rows)
   Counts: 29 carried + 87 restated + 8 new = 124.

   | What it proves | Tests (file under src/ unless stated) | Fate |
   |---|---|---|
   | Each item's row writes and reads back cell by cell | 79 item case rows in `catalog/collections/relations/<module>/item_test.rs`, written through `TableWrite::row` on ryo_table's fixture `CountingStore` and compared through `TableRead::cell` | restated (79) |
   | Lookups over the four services | `every_relation_is_found_by_its_name` (restated: 78, build 139's row says 80), `a_name_no_relation_has_finds_nothing`, `function_has_four_columns`, `a_column_is_found_by_name_in_its_relation`, `a_key_column_says_which_row_it_is`, `the_engine_gives_the_files_and_the_manifests_are_the_projects` (catalog/service_test.rs); `a_column_has_its_vocabulary_and_its_keyness` (description/service_test.rs); `values_survive_their_bits` (cells/service_test.rs) | carried (7), restated (1) |
   | What each relation declares (form, extent, size, keys, scope, notes) | `the_list_names_as_many_relations_as_the_catalog_has`, `every_catalog_relation_declares_its_scope`, `every_catalog_relation_declares_whether_it_needs_notes`, `node_table_relations`, `node_table_relations_map_every_column_once`, `every_relation_declares_what_its_form_requires`, `relations_of_one_row_for_a_file`, `relations_of_rows_for_each_element` (restated: 66, build 139's row says 68), `relations_of_a_row_for_a_pair`, `relations_that_promise_a_fill_by_key`, `declared_key_columns`, `key_columns_that_are_not_their_relations_own_once`, `node_table_relations_of_the_own_tree`, `node_table_relations_of_the_embedded_segments_too` (catalog/service_test.rs) | carried (13), restated (1) |
   | A Symbol cell's meaning | `a_declaration_word_reads_as_its_text`, `a_parameter_word_reads_as_its_text`, `a_value_word_reads_as_its_text`, `the_null_word_reads_as_its_text`, `a_mapping_word_reads_as_its_text`, `a_dependency_word_reads_as_its_text`, `a_name_a_file_wrote_is_no_word`, `a_number_past_the_last_word_is_no_word` (terms/service_test.rs) | carried (8) |
   | Absence reasons | `every_reason_has_a_name_of_its_own` (terms/service_test.rs) | carried |
   | The seal | `fail_relation_defined_by_a_language` (tests/ui/) | restated; tests/compile_fail.rs runs it |
   | Restored from main | `optional capability identities round trip without weakening baseline` (description/service_test.rs) | restated |
   | Doc examples | the doctests (about 34), each calling the concept method | restated |
   | The catalog check (from ryoql) | `succeeds`, `fails`, `succeeds` (catalog/service_test.rs) | restated (3) |
   | Keys derived from the form | `is_key_equals_the_twelve_columns_it_replaces` (build 139's 13 less the key of a relation that left), `a_keys_only_column_is_plain` (catalog/service_test.rs) | new (2) |
   | Form and tree reading | `every_form_names_its_one_extra_fact`, `tree_reading_names_the_six_relations_the_engine_reads_from_the_tree` (catalog/service_test.rs) | new (2) |
   | Symbol meaning corners | `symbol_meaning_names_every_corner` (terms/service_test.rs) | new |
   | A cross-file name is its hash | `a_cross_file_name_is_equal_ordered_and_hashed_by_its_hash` (cells/service_test.rs) | new |
   | The RowWriter contract | `row_writer contract cases` (row_writer/fixtures/contract.rs; run by `Written` here, its rows read back through `Written::read`, and by outbound/language's filler writer); compare retained reports with the entire expected sequence after later writes | new |
   | No allocation per lookup | `columns_answer_a_static_slice` (tests/allocations.rs, alone in its process under `dhat::Alloc`, over all 78) | new |

6. PROFILE (profiling.md, PATTERN.md section 9, the locked spec: spec.md section 9)
   TAKES INSTRUMENTS: none: **takes no `I: Instruments`.** Name scans borrow static data. Other scalar calls use a match,
      shift or slice. The caller measures traversal. A per-file fill is generic; the erased project entry dispatches
      once per project row. Keep hot project loops generic. There is no local point on a
      per-element, per-row or per-cell call). The two calls that walk a list (`declared_terms`, `words_of`) run once per
      run or per word block, inside a caller that holds the kit. A kit held by a `Copy + Default` unit service that
         never
      calls it is a hollow field. Below the callers' points `ryo_relations` is measured out of process by crate
      (Callgrind `CRATE ryo_relations`).
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row or per element; measured out of process by crate
      `Catalog::name`, `columns`, `kind`, `kinds` (per relation or column, generated per item): none: per-element
      `Catalog::all`, `relation_named`, `column_named` (lookup by name): none: per-element
      `Catalog::is_key`, `number_of`, `relation_of`, `host_cell_kind`, `kind_column`: none: per-element
      `Catalog::scope_of`, `fact_form`, `key_columns`: none: per-element
      `Catalog::effective_extent`, `covers_own_tree_for`: none: per-element
      `Description::class_of`, `folder_of`, `promise_of`, `provenance_of`, `is_declaring`, `kind_name`: none:
         per-element
      `Description::vocabulary_of`: none: per-element
      `Description::needs_notes`, `capability_relation`: none: per-element
      `Terms::is_term`, `symbol_meaning` (a Symbol cell's meaning): none: per-cell
      `Terms::term_symbol`, `unknown_symbol`, `owner_of`, `reason_name`: none: per-element
      `Cells::to_bits`, `from_bits` (a typed cell to its word and back): none: per-cell
      `Cells::node_id`, `node_file`, `node_position`, `diagnostic_id`: none: per-cell
      `Cells::location`: none: per-cell
      `RowWriter` / `Rows<Row>` (the typed row sink a language writes): none: per-row
      `RelationsItem` (one catalog item per relation, sealed): none: per-element
      `Term` (the handle of `Terms`): none: per-element
      swap the catalog: none: per-element
   SWAPPABLE PARTS: none
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the four unit services built by `Default` and the
      crate's `fixtures`: one bench per method of `Catalog`, `Description`, `Terms` and `Cells`, each at N and 4N
         printing
      ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   MAY IMPORT: table, tree (no measure in [dependencies]); dev only: dhat =0.3.3 (the allocation test, build 139's
      counter)
   DONE WHEN: (run by the integrator once benchmarks (.25) has joined; listed again in item 9's INTEGRATOR half)
      cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3
         exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_relations --by-crate --observers all --out /tmp/ryo_relations-profile
         exits 0 and writes /tmp/ryo_relations-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static \
         domain/relations && python3 \
         /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs \
         /tmp/ryo_relations-profile --crate ryo_relations
         prints nothing

7. HOLD THE PERFORMANCE
   No perf gain's code lives here; the catalog holds the declarations these rows depend on (sheet.md section 7):

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 3, upgrades.md §7 | general relations for the benchmark query | no catalog move or listing change for the query rewrite |
   | 4 (live): project relations only where needed | `RowScope::Project` | `scope_of` |
   | 7 (live): the plan's cut by partition | `SCOPE` | `scope_of` |
   | 12 (live): node tables never filled, filled relations at first read | `FactForm` | `fact_form` |
   | 24 (live): one provider call per file | `FactForm`, `NodeExtent` | `fact_form` |
   | 31 (live): a language publishes a fact as a relation | the `binding_resolution`, `lookup_scope` items | `RelationsItem` |
   | 39 (live): tree relations read in place as columns | `FactForm::NodeTable`, `NodeColumn` | `fact_form`, `NODE_COLUMNS` |
   | 44 (live): facts written as columns of a catalog relation | `FactForm::Filled` with `FilledKey` | `fact_form`, `key_columns` |
   | 56 (live): rule text over `token_link`, `annotation_evaluation` | those two items, declared once | their items, `columns`, `FactForm::Filled` |

   It must add no run-time cost: ordered relation and column name scans borrow static data; `columns(..)` a
   static slice (two allocations per project row today, zero after); `symbol_meaning`, `is_term`, `to_bits` `#[inline]`
   and allocation-free. Room kept for later gains: `SIZE` (in `FORM`), `KEYS`, `is_key`, `key_columns`, `declared_terms`
   stay even without a caller.
   Mechanisms it must not change (mechanisms.md): M8 (`Relation` values resolved at each worker's binding).
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 per crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $E/build/one-engine/scripts/price-root-split.py <tag>` for fastapi, dagster, hono, ripgrep, root (item 9) | Integrator |
   | G3 allocator calls | `python3 $E/build/one-engine/scripts/price-malloc-calls.py <tag> $p` per workload | Integrator, gate |
   | Peak cells | `gate-window.py gate<rev> b139=$R new=<images>@<rev>` then `gate-compare.py gate<rev>` (gate-outcome.md:76-78) | gate |
   | No allocation per lookup | `cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures` (tests/allocations.rs) | Integrator |
   | Growth per method | `cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3` | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | The crate's `benches/performance.rs` (divan, every method of the four services at N and 4N, Asymptote lock `performance/relations`) | name scans keep declaration order and allocate nothing; scalar matches and static slices meet G1/G3 | `cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3` | exits 0, three growth measures per bench; the lock holds | Builder compiles it; Integrator runs it |
   | Python provider `fillers` bench (`languages/python/benchmarks/provider/performance/fillers/bench.rs:13`, per relation ns-per-element, growth-percent) | `Relation` and `Column` keep their names; it measures the same thing; its Asymptote lock is added by benchmarks decision 5 | run by the languages' integrator line (languages/brief.md) | builds against this listing | Integrator |
   | The growth harness (a contract test) | `fact_form`, `key_columns`, `all`, `columns` unchanged | runs with the languages' tests | passes | Integrator |
   | Ruff, Oxlint, Clippy parity | every rule gives the reference linter's answers over the catalog's relations | `cd crates/ryo && benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff && benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint && benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy`, then `three-scores.py gate<rev>` (benchmarks/brief.md) | same PASS, FAIL, DEFERRED counts as build 139; SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | Integrator, gate |
   | 12-workload findings | findings identical to build 139 | `bash $E/build/ports/short-check.sh <rev>` | every step PASS, exit 0 | Integrator after the domain layer, gate |
   | Bar-table window (`window-nine.sh`: quiet-nine) | the heap1, heap10 cells above | `for r in 1 2 3; do bash $E/build/codex/lane.sh window bash $E/build/tm-int/scripts/window-nine.sh gate<rev>r$r "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>"; done` | every cell at build 139 or better beyond its NF | gate |
   | Price line by crate (Callgrind) | G1 for `ryo_relations` and the total, G3 | item 9 INTEGRATOR `PRICE_BY_CRATE=1` line; `price-malloc-calls.py` | within +0.2% / +0.5% | Integrator, gate |
   | Allocation test | `columns(..)` allocates nothing over all 78 relations | `cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures` | `columns_answer_a_static_slice` passes | Integrator |

   No benchmark names the catalog itself; the lint images, the Tastemaker check and the `benchmark` crate name no
   `ryo_relations` item.

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-relations` | (`idiomatic.arch/crate`, package idiomatic-sh-ryo-relations, library ryo_relations; tm-entries.md:49) |
   | `domain-relations` | (`idiomatic.arch/domain@0.1.0`, `contracts = ["row_writer"]`; names the crate-private `form/`; tm-entries.md:50); it replaces `nu-hex-relations` |
   | `internal-package-allowlist` for relations' Cargo.toml, `allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree", "idiomatic-sh-ryo-measure"]` | (tm-entries.md:51) |
   | `catalog-lists-every-item` | (re-point of line 72: collection `catalog/collections/relations.rs`, catalog `catalog/service.rs`, except `interface`; tm-entries.md:52) |
   | `grammar-lists-every-parser` | (relations words at `catalog/constants.rs`; line 73) |
   | workspace rules `no-default-trait-methods` | (includes relations), `static-domain-interfaces`, `no-cell-copies` |
   | the `domain` spec's rules on this crate | concept 0.2.0 (each concept has `interface.rs` with one trait named for its directory, `kind-suffix` 0.2.0, `interface-shape` 0.2.0, and `service.rs`, `service-shape` 0.2.0: impls, one unit `<Dir>Service`, no `pub fn` outside an impl); `row_writer` has `fixtures/contract.rs` and no service; `domain-dependencies`; `no-hex-folders`; `root-declares` (lib.rs only `mod` and `pub use`); `io-at-boundary`; `orphan-rust-files`; `no-default-trait-methods`; `no-runtime-fixtures`; `hollow-artifacts`; collection and item 0.1.1 (`catalog-lists-every-item`) |
   | `test-only-features` lists `idiomatic-sh-ryo-relations/fixtures` | (tm-entries.md:391) |
   | profiling rules `instruments-composed-at-edge`, `no-local-timing`; `service-takes-instruments` holds with nothing to check | (tm-entries.md:679) |

## 4. Checklist

C = the contracts folder (`$SHEETS`).

| # | Check (shortened) | How you verify it for this crate | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | `grep -n '^# \(USE CASES\|PORTS\|FACTORIES\|NO LONGER PUBLIC\)' $SHEETS/domain/relations/api.txt` shows the four in order | Builder |
| A2 | one trait per concept, named for its directory | `Catalog`, `Description`, `Terms`, `Cells` in their interface.rs; `RowWriter` in row_writer/interface.rs | Builder |
| A3 | each port declared by its user or a shared crate the sheet names | `RelationsItem`, `Term`, `RowWriter`, `Rows` (api.txt:434-496) catalog items implement RelationsItem locally; languages supply row sinks, declared here | Builder (read) |
| A4 | everything to implement a port is public | listing-diff clean: the ports' associated types, consts and types are on the listing | Builder |
| A5 | everything else private, with a reason | the 31 `SURFACE private` items are `pub(crate)`; `form/` is `pub(crate)` throughout | Builder |
| A6 | one factory per adapter, only edges call factories | one unit service per concept (`Default`), composed at the edges | Integrator (`tm check` `factory-calls`) |
| A7 | built public API equals api.txt line for line | B2 compares rustdoc JSON to the full pinned catalog | Builder |
| B1 | no public `Option` | listing-diff clean; the named answers of item 3 | Builder |
| B2 | no bare primitives in public signatures | listing-diff clean (api.txt passes check-plain.py) | Builder |
| B3 | one definition per concept | listing-diff clean; `HostRelationName` defined here only, the SDK names it | Builder |
| B4 | every enum lists its variants, every struct its fields | listing-diff clean | Builder |
| B5 | no layout word in a signature | no `FactColumn`, `ColumnsView`, `Bits`, `Words` (item 9 `git grep` line) | Builder |
| C1 | long-lived dependencies injected through `new` | callers hold `R: Catalog` (and the others) as type parameters, built at the edge | Builder (read) |
| C2 | no method takes or returns a store type | n/a: no store type anywhere in the crate | - |
| C3 | methods take only what they act on | each call takes the relation, column, term or cell it answers (api.txt:34-352) | Builder |
| C4 | injected types generic; one environment trait past three dependencies | n/a: unit services with no collaborators | - |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | `grep -rn 'dyn ' src` prints nothing | Builder |
| C6 | only edges name concrete implementations | names no concrete collaborator | Builder |
| C7 | a fixture can implement each use case in a few lines; a test drives the crate | row_writer fixture sink and its contract cases (tests.tsv row_writer contract) | Builder |
| D1 | spec matches namespace (`domain`) | tm-entries.md:50 `idiomatic.arch/domain@0.1.0` | Integrator (`tm check`) |
| D2 | every file a concept directory plus a primitive name | `find src -name '*.rs'` equals item 1's tree | Builder |
| D3 | each concept one trait in interface.rs, implemented in service.rs, no I/O | catalog, description, terms, cells each interface.rs + service.rs; form/ crate-private; `grep -rn 'std::fs\|std::io' src` prints nothing | Builder |
| D4 | no file over the length rule, no catch-all names | `wc -l src/catalog/service.rs src/catalog/types.rs src/form/service.rs` each under 400; Integrator's `tm check` | Builder; Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | Cargo.toml `[dependencies]` holds table, tree, strum only; sheet IMPORTS: table, tree | Builder; Integrator `cargo tree` |
| E1 | no open row in tm-entries.md section 5.15 | every row for relations is FIXED (tm-entries.md section 5.15) | Builder (read) |
| E2 | `crate-relations` and its spec entry exist at the new path | tm-entries.md:49-50 | Builder (read) |
| E3 | any rule hard-coding an old path has its new version | `catalog-lists-every-item` re-pointed (tm-entries.md:52), `grammar-lists-every-parser` line 73 | Builder (read) |
| E4 | new rules relied on are drafted | `test-only-features` lists relations/fixtures (tm-entries.md:391); `static-domain-interfaces`, `no-cell-copies` drafted | Builder (read) |
| F1 | every live gain names a listing item that keeps it | item 6 table, rows 3, 4, 7, 12, 24, 31, 39, 44, 56 | Builder |
| F2 | hot data stays in the store; no per-cell crossing or `dyn` | ordered borrowed name scans; `columns` a static slice | Builder |
| F3 | allocation and crossing tests where the crate touches hot data | `columns_answer_a_static_slice` in tests/allocations.rs | Builder writes, Integrator runs |
| F4 | PERF names the gate cells, the bar-cell rule, G1 +0.2%, every improvement | Success table and peak table above | Builder (read) |
| G1 | every benchmark reaching this crate still builds and measures the same | item 6b: python `fillers` and the growth harness keep their names | Integrator |
| G2 | stderr keys and tracing events the gate reads still produced | n/a: OWNS none; the crate produces no stderr key or event | - |
| H1 | "Owns" is one thing | sheet.md:21 "The relation catalog: what each relation declares, down to the typed cells its rows are written in." | Builder (read) |
| H2 | each perf lever changeable inside this crate alone | sheet.md section 7, Aim 3 | Builder (read) |
| I1 | no open choice; every DONE WHEN line a command | `python3 $SHEETS/checks/check-workorders.py $SHEETS \| grep domain/relations` prints nothing | Builder |
| I2 | moves.tsv covers every file; sources real | every one of the 494 rows done as item 2; `git mv` for path-only rows | Builder |
| I3 | tests.tsv carries every old test or says why; contract tests for each port's adapters | item 5: 124 rows (item 9 MISSING loop); RowWriter contract cases for outbound/language's writer | Builder |
| I4 | every DONE WHEN command runs as written with its expected result | item 9; `$SHEETS` defined at the top | Builder |
| I5 | contracts still compile together | the crate builds against the stub workspace with `-Dwarnings` (item 9) | Builder |
| J1 | quoted signatures match the code at their revision | read each moves.tsv source at its revision before moving | Builder |
| J2 | ledger has no trait without a fate | ledger.tsv rows for the relations traits have fates (check-ledger.py passes) | Builder (read) |
| J3 | the spec matches the listing | spec.md section 5 against the built listing (Description without `summary`, `tree_reading`, `Cells`) | Builder (read) |
| K1 | dataflow.dot nodes match the listing | dataflow.dot:347-360 | Builder (read) |
| K2 | dataflow.py passes | `python3 $SHEETS/checks/dataflow.py $SHEETS` prints no line for relations | Integrator |
| K3 | the composition probe type-checks | `idiomatic-sh-ryo-probe` cold check, 0 errors 0 warnings | Integrator |
| L1 | no language concept | `python3 $SHEETS/checks/leaks.py $SHEETS` prints no line for relations; the two one-language items of moves.tsv rows 243-246 and 279-282 absent | Builder |
| L2 | no linter or rule concept | same `leaks.py` run | Builder |
| L3 | every relation, kind, word named comes from a language | one-language relations left for their languages; `tree_reading` replaces name matches (sheet.md 5L) | Builder |
| L4 | benchmark packs only under tools/ and languages/*/benchmarks/ | the crate reads no pack (`leaks.py`, `check-graph.py`) | Builder |
| M1 | a new semantic relation family needs no contract change | a semantic family is additive catalog items | Builder (read) |
| M2 | nothing assumes a parser fills a relation | `FactForm::Filled`: any filler, a type checker included | Builder (read) |
| M3 | repository-wide answers can reach rules | `scope_of` declares project-wide relations (`RowScope`) | Builder (read) |
| M4 | a whole-program phase first could be added | no method assumes the per-file phase | Builder (read) |
| M5 | nothing semantic folded or dropped | nothing folded | Builder (read) |
| N1 | wall time (P1) in the crate's profile | PROFILE DONE WHEN: `benchmark-collector profile` then `profiling.py outputs` prints nothing | Integrator |
| N2 | CPU time (P2) in the crate's profile | same commands | Integrator |
| N3 | phase clocks | n/a: no phase clock in this crate | - |
| N4 | start-up | n/a: not a start-up owner | - |
| N5 | warm and one edit | n/a: does not own them | - |
| N6 | CPU samples (P6) by crate | `profiling.py outputs /tmp/ryo_relations-profile --crate ryo_relations` prints nothing | Integrator |
| N7 | off-CPU per point | n/a: no point; every catalog call answers one element (profiling.md:242) | - |
| N8 | call time per point | n/a: no point (profiling.md:243) | - |
| N9 | latency distribution per point | n/a: no point (profiling.md:244) | - |
| N10 | thread utilisation | n/a: runs no workers | - |
| N11 | start-up by crate (P12) | `profiling.py outputs` prints no MISSING line for ryo_relations | Integrator |
| N12 | instructions (P13) within +0.2% (G1); the `PRICE_BY_CRATE=1` command carried | item 9 INTEGRATOR price line | Integrator |
| N13 | inclusive instructions (P14) | `profiling.py outputs` (no point rows owed) | Integrator |
| N14 | simulated cache misses (P15) | `profiling.py outputs` | Integrator |
| N15 | branch mispredictions (P16) | `profiling.py outputs` | Integrator |
| N16 | hardware counters (P17), or `unsupported` | `profiling.py outputs` | Integrator |
| N17 | peak RSS (P18) | `profiling.py outputs` (the profile runs the crate's bench) | Integrator |
| N18 | peak heap (P19) | `profiling.py outputs` | Integrator |
| N19 | heap at peak by crate (P20) | `profiling.py outputs` | Integrator |
| N20 | allocator calls (P21), G3 +0.5% | `profiling.py outputs`; `price-malloc-calls.py` | Integrator |
| N21 | allocated bytes (P22) | `profiling.py outputs` | Integrator |
| N22 | allocations independent of N on the per-file path | n/a: not on the per-file path (profiling.md section 3 P23 `n`); F3's `columns_answer_a_static_slice` still holds | - |
| N23 | cell crossings | n/a: touches no stored cell | - |
| N24 | retained bytes | n/a: keeps no answers past the run | - |
| N25 | page faults (P26) | `profiling.py outputs` (bench) | Integrator |
| N26 | context switches (P27) | `profiling.py outputs` (bench) | Integrator |
| N27 | CPU migrations (P28) | `profiling.py outputs` (bench) | Integrator |
| N28 | system calls by crate, 0 for domain | `profiling.py outputs` (NO_IO lists it: 0) | Integrator |
| N29 | file bytes by crate, 0 for no I/O | `profiling.py outputs` (0) | Integrator |
| N30 | kept-store size | n/a: keeps no records | - |
| N31 | session counters | n/a: feeds no session counter | - |
| N32 | node counters | n/a: counts no node runs | - |
| N33 | rows in and out per point | n/a: makes no rows at a point | - |
| N34 | outcomes per point | n/a: no point; `relation_named`'s answer is per name at load (profiling.md:269) | - |
| N35 | growth: N and 4N, three measures, Asymptote lock | BENCH line; `cargo bench ... --sample-count 3` prints the three per bench | Builder writes, Integrator runs |
| N36 | micro-bench covers every public method | benches/performance.rs has one bench per method of `Catalog`, `Description`, `Terms`, `Cells` | Builder |
| N37 | per-rule compile and case times | n/a: compiles no rules | - |
| N38 | binary size by crate (P39) | `profiling.py outputs` | Integrator |
| N39 | compile time by crate (P40) | `profiling.py outputs` | Integrator |
| N40 | tool: clock | n/a: no point drives a slot | - |
| N41 | tool: allocations | n/a: no point | - |
| N42 | tool: counts; `<crate>_enters_every_point` | n/a: no point, so no such test owed | - |
| N43 | tool: trace | n/a: no point | - |
| N44 | tool: instructions | n/a: no point | - |
| N45 | tool: samples | n/a: no point | - |
| N46 | tool: heap | n/a: no point | - |
| N47 | tool: hardware | n/a: no point | - |
| N48 | run counters only through the kit | n/a: reads no run counter (OWNS none) | - |
| N49 | every crossed constructor takes the kit | n/a: four field-less unit services, each crossed per element (api.txt:497-521) | - |
| N50 | typed points enum | n/a: POINTS none, so no `RelationsPoint`; no `PointName(` in src | - |
| N51 | no point in a per-cell, per-row, per-element or per-token loop | NOT MEASURED AT A POINT lines in item 4; `grep -rn 'ryo_measure' src` prints nothing | Builder |
| N52 | every part worth swapping injected | SWAPPABLE PARTS none equals spec.md section 9 | Builder (read) |
| N53 | only edges pick the tools | `grep -rn 'ryo_profile\|profile_tools' .` in the crate prints nothing; the allocation test uses `dhat` (build 139's counter) | Builder |
| N54 | zero cost off | the crate composes nothing; G1, G4, G5 on the images | Integrator, gate |
| N55 | per-step point landing-gate line | n/a: no per-step point | - |
| N56 | brief has its PROFILE item with every label and DONE WHEN | `python3 $SHEETS/checks/profiling.py static domain/relations` prints nothing | Builder |
| N57 | a crate taking the kit names `measure` in IMPORTS and MAY IMPORT | n/a: takes no kit; measure is a dev-dependency only | - |
| N58 | no withdrawn profiling design | `profiling.py static` silent | Builder |
| N59 | the crate appears in every per-crate measure | `profiling.py outputs` prints no `MISSING <measure> ryo_relations` | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-relations --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing |
| B3 | every test that reaches no stub body passes | `cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | every doctest that reaches no stub body passes | `cargo test --doc -p idiomatic-sh-ryo-relations --no-fail-fast` | none ignored; each failing doctest panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B5 | every tests.tsv test exists by name | see B5 below | prints nothing |
| B6 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-relations --all-targets --features fixtures -- -D warnings` | exits 0 with no warning |
| B7 | all 78 items are present | `ls crates/ryo/crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations \| grep -c '\.rs$'` | prints 79 (78 item module files + interface.rs) |
| B8 | no layout word, no `EXTENT`/`SIZE` const, no replaced `Option` function | see B8 below | prints nothing |
| B9 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static domain/relations` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo +nightly rustdoc -p idiomatic-sh-ryo-relations --lib -- -Z unstable-options --output-format json --document-hidden-items && \
  python3 "$C/domain/relations/catalog_diff.py" target/doc/ryo_relations.json
# B5: every test name in tests.tsv appears in the crate.
tail -n +3 $C/domain/relations/tests.tsv | cut -f3 | sed 's/^[a-z_]*: //' | grep -v ' (' | while read n; do
  grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-relations || echo "MISSING $n"
done
# B8: none of the removed layout words, consts or Option-answering functions is back.
git grep -n -E -e 'pub struct (Bits|FactColumn|ColumnsView|Words)\b|const EXTENT|const SIZE' \
  -e 'fn (node_extent|relation_size|term_text|unknown_reason|optional_capability)\b' \
  -- crates/ryo/crates/domain/idiomatic-sh-ryo-relations && exit 1
status=$?
case "$status" in 1) ;; *) exit "$status" ;; esac
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row passes against the real crates | `cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures` | passes: 79 item rows, the service rows, tests/ui, tests/allocations.rs |
| I2 | the doctests pass | `cargo test --doc -p idiomatic-sh-ryo-relations` | passes |
| I3 | the crate imports only table, tree and strum | `cargo tree -p idiomatic-sh-ryo-relations -e normal --depth 1` | lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, strum only |
| I4 | Tastemaker passes on the crate | `(cd crates/ryo && tm check)` | with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-relations |
| I5 | instructions within +0.2% of build 139 (G1) | see I5 below | no BREACH line (the script exits 1 when `ryo_relations`, any crate of at least 1% of build 139's total, or the total is past +0.2%; below that floor `ryo_relations` is judged inside the total) |
| I6 | allocator calls within +0.5% of build 139 (G3) | see I6 below | MALLOC delta no more than +0.5% on each and no BREACH line |
| I7 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I8 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_relations --by-crate --observers all --out /tmp/ryo_relations-profile` | exits 0 and writes /tmp/ryo_relations-profile/by-crate.json |
| I9 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_relations-profile --crate ryo_relations` | prints nothing |

```bash
# I5: instruction counts by crate on each gate workload, compared with build 139
# (run after gate-nocopy.md G1 step 1 has traced HEAD).
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py $(git rev-parse HEAD) || echo "BREACH $p"
done
# I6: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py $(git rev-parse HEAD) $p || echo "BREACH $p"
done
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add anything that is not on the sheet; remove no contract |
| use `Option` in a public signature, a bare primitive, or any `#[allow]`, `#[expect]` or allowlist entry |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts; touch no file outside this crate's folder and the files moves.tsv names |
| add a public item not on api.txt |
| read `KEYS` in `is_key` |
| answer `Option` from any public call |
| make a catalog call `dyn` |
| let any function allocate per call on a row path |
| drop a declaration kept for build 139's speed (`FORM`, `NODE_COLUMNS`, `KEYS`, `key_columns`, `declared_terms`) for having no caller |
| keep a public free function (every one is a method) |
| build `Description::summary`, `Holds` or an item's `summary()` (describe is dropped) |
| carry the two one-language relation items of moves.tsv rows 243-246 and 279-282 (they belong to their languages) |
| time, count or trace anything; import `ryo_measure` in `[dependencies]` or `ryo_profile` anywhere; build a kit or a tool |
| put a point inside a per-cell, per-row, per-element or per-token loop |
