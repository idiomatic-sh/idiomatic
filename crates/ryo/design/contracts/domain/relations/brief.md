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
| api.txt | the exact public interface: all USE CASES, PORTS and FACTORIES, then NO LONGER PUBLIC with the reasons for private and dropped items |
| moves.tsv | every file or range to move, from where, and how it changes (507 rows) |
| tests.tsv | every test that must pass (127 rows) |
| sheet.md | the evidence: 5b (changed lines), 5c (lines kept for speed), 5d (restored from main), 5f (no `Option`), 5g (domain pattern), 5t (Tastemaker and the Files tree), 5L (leaks), 6 (proof), 7 (perf gains), 8 (benchmarks), 9 (checks), 10 (decisions), Profiling |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), what you may touch (section 7), the lint settings, the PR stack |

| Dependency kind | Crates |
|---|---|
| Ryo crates imported | `idiomatic-sh-ryo-table`, `idiomatic-sh-ryo-tree` (generated stubs, BUILD.md section 3 step 3) |
| Outside crates | `strum` =0.27.2 with `derive` (build 139's workspace pin) |
| Dev | `trybuild` =1.0.120, `dhat` =0.3.3 (the allocation test, build 139's counter), `divan` =0.1.21 |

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
- Decision 14 applies the measured upgrades from the first implementation. Relations keeps whole fills;
  benchmarks owns the I001 rewrite and its gate in upgrades.md §7.

The owner binds selected Relation inputs once per compatible load and language before spread. Workers read
BoundPrograms. D1 keeps other worker-local records at first ask.

- describe is dropped: the moves.tsv, tests.tsv and api.txt lines marked `dropped` are the instruction.

Use builds/27-gate.txt’s shell for gate rows. Run builder commands in crates/ryo with these Bash bindings:

```bash
set -eu
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
SHEETS=$C
E=/workspaces/ryo-poc-evidence/next
S=$E/build/one-engine/scripts
CAP=$(mktemp -d)
```

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exit 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`, clippy `-D warnings` (section 5) | Builder (against stubs) |
| S2 | public interface equals api.txt | prints nothing | rustdoc JSON through `domain/relations/catalog_diff.py` (section 5) | Builder (against stubs) |
| S3 | every tests.tsv test passes | the 127 rows, nextest and doc tests, all pass, none ignored; against stubs a stub `todo!()` failure is listed STUB-GAP | section 5 | Builder; Integrator for the full run at join |
| S4 | checklist A to N | every applicable line PASS | section 4 | Builder and Integrator per row |
| S5 | findings identical to build 139 | identical on the 12 workloads and the identity step of `short-check.sh` (BUILD.md section 2, "Same answers") | `bash "$P/short-check.sh" "$PWD" --images "$images"` | Integrator after the domain layer joins, gate |
| S6 | instructions in ryo_relations (G1) | no more than +0.2% against build 139 when the crate is at least 1% of build 139's total on that bench; below that floor it is judged inside the total (gate-nocopy.md:13, :68); Callgrind exclusive Ir by crate on fastapi, dagster, hono, ripgrep, root, median of 3 passes | `PRICE_BY_CRATE=1` (section 5) | Integrator, gate |
| S7 | program total instructions (G1) | no more than +0.2% on the `totals` line of both traces, same five workloads (gate-nocopy.md:13, step 4) | same run | Integrator, gate |
| S8 | allocator calls (G3) | no more than build 139 +0.5% per workload (gate-nocopy.md:15, :94) | `price-malloc-calls.py` | Integrator, gate |
| S9 | bar cells: peak heap at one and ten workers on the eight benches and the Tastemaker replay | `median(new) <= median(b139) x (1 + NF)` per cell (gate-outcome.md:40-41); values and floors in the table below | gate-window.py, three passes per arm in one quiet window | gate (bead .27) |
| S10 | no run-time cost added | ordered borrowed scans (up to 78 names or one relation’s columns); misses and hits allocate nothing; `columns(..)` a static slice (zero allocations per project row, two at build 139); `columns_answer_a_static_slice` passes; G1 and G3 hold | `cargo nextest run -p idiomatic-sh-ryo-relations` | Integrator at join |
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
   - `[dev-dependencies]` holds dhat =0.3.3, trybuild =1.0.120 and divan =0.1.21.
   - The crate declares no Cargo features. Its unit tests and compile probes use private local mocks. The checks
     crate of item 5b is a separate package and not a dependency of this one.
   - `[[test]] name = "allocations"` (path `tests/allocations.rs`); `[[bench]] name = "performance"`, `harness = false`.
   The src tree to create (sheet.md 5t; each directory's module file `<dir>.rs` beside it holds `mod` lines only):

   ```text
   crates/ryo/crates/domain/idiomatic-sh-ryo-relations/
   ├── Cargo.toml                             # manifest: table, tree, strum; dev dhat, divan, trybuild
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
       ├── cases.rs                           # the case harness every carried test names (cfg(test))
       ├── catalog.rs                         # mod lines of catalog/
       ├── catalog/<value>/value.rs  # folder, name_ref: private representation and conversions
       ├── catalog/                           # what a query and a plan read of each relation
       │   ├── interface.rs                   # Catalog (18 methods)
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
       ├── description/<value>.rs             # mod value only
       ├── description/<value>/value.rs       # seven owned names, private boxed text and conversions
       ├── description.rs                     # mod lines of description/
       ├── description/{interface.rs, service.rs, service_test.rs, types.rs}   # Description (6 methods), the shared names
       ├── terms.rs                           # mod lines of terms/
       ├── terms/<value>/value.rs  # reason_name, unknown_reason, symbol: private representation and conversions
       ├── terms/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # Terms (handle Term), NO_SYMBOL
       ├── cells.rs                           # mod lines of cells/
       ├── cells/<value>/value.rs  # file_id, integer, node_id, place_number, text_hash, worker_number: private representation and conversions
       ├── cells/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # Cells, the typed cells
       ├── row_writer.rs                      # mod lines; #[cfg(test)] mod interface_test;
       ├── row_writer/<value>/value.rs  # report_text, row_kind: private representation and conversions
       └── row_writer/{interface.rs, types.rs, constants.rs, interface_test.rs}   # RowWriter, Rows<Row>, private test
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

2. MOVE THE CODE (moves.tsv, 507 rows)
   Counts by kind: 49 left-behind, 99 path-only, 3 restored-main, 168 rewritten, 188 signature.

   `catalog/collections/relations/` (the 78 items: 312 rows, plus `interface.rs`)

   | Source (2a207464c) | Destination (under src/catalog/collections/relations/) | Kind (rows) | What changes |
   |---|---|---|---|
   | relations/relations/collections/relations/<module>.rs | <module>.rs | path-only (78) | the item's module file |
   | .../<module>/item.rs | <module>/item.rs | rewritten (78) | implement From<[Item; 0]> for CatalogMembership, retaining each declaration and its listed doc edits |
   | .../<module>/item_test.rs | <module>/item_test.rs | signature (78) | Pass words(row) to the local TableWrite mock. Compare the borrowed cells in column order with the expected words and assert one row. |
   | .../<module>/constants.rs | <module>/constants.rs | signature (76), rewritten (2: binding_resolution, format_specification) | `name`, `column_name` `pub(crate)`; `summary()` dropped (describe is dropped); doc examples restated to the Catalog methods |
   | .../collections/relations/interface.rs | interface.rs | rewritten | opaque CatalogMembership; RelationsItem requires its array conversion and keeps the associated declarations in api.txt |

   `catalog/` (31 more rows)

   | Source | Destination (under src/) | Kind | What changes |
   |---|---|---|---|
   | (new) | catalog.rs, catalog/collections.rs | rewritten (2) | mod lines; `pub mod relations;` |
   | 2a207464c:relations/relations/collections/relations.rs | catalog/collections/relations.rs | rewritten | one mod line per item |
   | (new) | catalog/interface.rs | rewritten | `pub trait Catalog`, 18 methods (`tree_reading` included) |
   | (new) | catalog/service.rs | rewritten | `pub struct CatalogService;` (Clone + Copy + Default, no field), `impl Catalog`: `fact_form`, `scope_of`, `key_columns`, `is_key`, `effective_extent`, `covers_own_tree_for`, `tree_reading` each `#[inline]` and answered by `FormService`; the other eleven from the rows moved here |
   | relations/relations/service.rs:1-33 | catalog/service.rs | rewritten | imports |
   | relations/relations/service.rs:35-162 | catalog/service.rs | signature | `name`, `columns` (`&'static [Column]`, a private per-item slice; decision 9), `column_name`, `kind`, `kinds`, `relation_of` |
   | relations/relations/service.rs:183-210 | catalog/service.rs | signature | `all`, `relation_named -> RelationLookup`, private `kind_column -> KindColumn`, `column_named -> ColumnLookup` (no Option) |
   | relations/relations/service.rs:241-249 | catalog/service.rs | rewritten | `number_of -> ryo_table::Count`; its const form private; no `#[expect]` and no `as`: one `match` of positions generated by the `each_relation!` callback with a recursive `@count` rule (decision 11) |
   | relations/catalog/service.rs:1-131,142-168 | catalog/service.rs | rewritten | `each_relation!` (`#[macro_export]`, public); `relation_names!` `#[macro_export]` `#[doc(hidden)]`, public (every `each_relation!(cb)` expands it in the caller's crate); `optional_relations!`, `kept_relations!` private; L27 and L69 drop (the two relations that leave) |
   | values/hosted/service.rs:6-14 | catalog/service.rs | signature | `kind_of(HostKind) -> CellKind` becomes `Catalog::host_cell_kind` |
   | relations/relations/service_test.rs | catalog/service_test.rs | rewritten | its eight rows split: catalog six, description one, cells one |
   | relations/catalog/service_test.rs | catalog/service_test.rs | signature | the 14 rows, calls through `CatalogService` |
   | relations/relations/types.rs:197-216 | catalog/types.rs | path-only | `Class` |
   | relations/relations/types.rs:235-273 | catalog/types.rs | signature | `Relation` and `Column` expansions; the RowWriter bundle moves to row_writer/interface.rs |
   | relations/relations/types.rs:303-312, :334-350, :408-427, :454-492 | catalog/types.rs | path-only (3), signature (1) | `Provenance`; private `RelationDeclaring`, public `ColumnKeyness`; `FilledKey` (doc "which column identifies a row"); `NodeExtent`, `RelationSize` |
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
   | (new) | description.rs, description/interface.rs | rewritten (2) | mod lines; `pub trait Description`, 6 methods (`summary` dropped) |
   | (new) | description/service.rs | rewritten | `DescriptionService` (Clone + Copy + Default, no field) |
   | relations/relations/constants.rs:7-18 | description/service.rs | signature | `private DescriptionService::kind_name(&self, CellKind) -> NameRef<'static>` |
   | relations/relations/service.rs:35-162 | description/service.rs | signature | `folder_of`, `class_of`, `provenance_of` (const form private), `promise_of` (was `optional_capability -> Option`); `summary` and `Holds` dropped |
   | relations/relations/service.rs:164-172 | description/service.rs | path-only | `capability!` |
   | f4ae3bd802:relations/relations/service.rs:176-191 | description/service.rs | restored-main | `capability_relation(OptionalCapability) -> Relation`; a private inherent const helper (decision 4) |
   | f4ae3bd802:relations/relations/service.rs:199-210 | description/service.rs | restored-main | `is_declaring(Relation) -> RelationDeclaring`; a private inherent helper (decision 4) |
   | relations/relations/service.rs:297-325 | description/service.rs | signature | `Description::vocabulary_of` |
   | relations/catalog/service.rs:170-308 | description/service.rs | signature | `Description::needs_notes` |
   | f4ae3bd802:relations/relations/service_test.rs:114-119,174-232 | description/service_test.rs | restored-main | the capability round-trip row and `optional_promises_are_closed` counts all 41 optional pairs plus one independent baseline sentinel (42) |
   | values/descriptions/types.rs:124-176 | description/types.rs and value modules | signature | `LanguageName`, `RelationName`, `KindWord`, `FieldWord`, `FixedName`, `KindVocabulary`, `KindVocabularies` |
   | values/hosted/types.rs:1-23 | description/types.rs | rewritten | `HostedRelation { name: HostRelationName, columns: Vec<HostedColumn { name, kind }> }`: values' form and the SDK's `HostDeclaration` folded into one; `HostedRelation` and `HostedColumn` derive Clone, Debug, PartialEq, Eq (build 139) |
   | values/hosted/types.rs:53-66 | description/types.rs and value modules | signature | `HostColumnName`, `HostKind` |
   | 2a207464c:sdk/src/domain/host/types.rs:13-21 | description/types.rs and value modules | signature | `HostRelationName` and its Display; the SDK names ryo_relations' |

Each opaque value lives in its concept’s snake-case value directory, with its payload and constructors in value.rs.
The concept’s types.rs re-exports the value at its listed path. Integer constants use from_le_bytes and borrowed
text constants use literal. Runtime callers use From in each direction.
Only NameRef, ReasonName, UnknownReason, FileId, Integer, Symbol and RowKind expose const construction.
PlaceNumber, WorkerNumber and ReportText have crate-private const constructors for the local constants.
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
   | (new) | row_writer.rs | rewritten | mod lines; `#[cfg(test)] mod interface_test;` |
   | relations/relations/types.rs:235-271 | row_writer/interface.rs | rewritten | the RowWriter bundle (macro-generated trait and blanket impl) as its own expansion |
   | relations/relations/types.rs:275-288 | row_writer/interface.rs | path-only | `Rows<Row>`, the handle of RowWriter |
   | relations/relations/types.rs:290-301, :352-354 | row_writer/types.rs | rewritten (2) | `Missing`, `RowKind`; `ReportText` |
   | relations/relations/constants.rs:189-190 | row_writer/constants.rs | signature | `UNLOCATED: ReportText<'static>` |
   | (new) | row_writer/interface_test.rs | rewritten | Test the blanket writer with private local sinks; compare ordered writes and exact partial reports for the current file and two explicit files. |

   Crate root and tests (9 rows)

   | Source | Destination | Kind | What changes |
   |---|---|---|---|
   | (new) | src/lib.rs | rewritten | concept mod lines; flat pub use; 78 `pub use ... ::<module>::item as <module>` |
   | 2a207464c:relations/src/cases.rs | src/cases.rs | rewritten | the case harness every carried test names (`crate::cases`); private `cfg(test)`, local writer mocks |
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
   | relations/relations/fixtures.rs | its wrappers are Catalog/Cells methods now |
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

3. MATCH THE INTERFACE (api.txt)

   | Section | Listing | What |
   |---|---|---|
   | USE CASES | expanded | traits `Catalog` (18 methods), `Description` (6), `Terms` (8), `Cells` (7); the types they reach (`Relation`, `Column`, `FactForm`, the lookups, the typed cells, the vocabularies, the shared names, `HostedRelation` and `HostedColumn` deriving Clone, Debug, PartialEq, Eq) with their `[derives: ..]` and the hand-written impls (`Display` of `Integer`, `Flag`, `Folder`, `NameRef`, `HostRelationName`; `AsRef<Path>` of `Folder`; `Name`'s equality, order and hash by its hash, `[hand-written]`); `each_relation!`, `relation_names!` and the 78 `<relation>!` (the last two `#[doc(hidden)]`); the constants `CONTEXT`, `NUMBER`, `PARENT`, `SOURCE`, `SYNTAX_ERRORS`, `UNPARSED`, `DIAGNOSTIC_BASE`, `CROSS_FILE`, `CROSS_PLACE`; `pub use ryo_table::NO_SPAN`; the 78 item modules re-exported as `<module>`; flat root re-exports |
   | PORTS | expanded | `RelationsItem` (its associated types and consts) and its opaque `CatalogMembership`, `TreeColumn<C>`, `Term` (`BLOCK`, `number`, `text`) and its six closed sets, `RowWriter`, `Rows<Row>` (`write`, `partial`, `partial_at`), `Missing`, `RowKind` |
   | FACTORIES | expanded | `CatalogService`, `DescriptionService`, `TermsService`, `CellsService`, each with its trait impl, Clone, Copy, Default and root re-export |

   Must NOT be public (pub(crate); the 44 `SURFACE private` lines): the 14 other name constants (`BOOLEAN`, `CATALOG`,
   `FLOAT`, `IMPORT`, `INTERPRETER`, `KIND`, `LOWERED`, `ORIGIN`, `PACKAGE`, `RAISED`, `REFERENCE`, `REPLACEMENT`,
   `TAG`, `TARGET`) and their re-exports, the internal lookup methods and results, three const constructors and
   the three collection macros
   (`kept_relations!`,
   `optional_relations!`, `relation_row!`); the whole crate-private concept `form/`. Dropped (not built):
   `Description::summary`, `Holds`, each item's `summary()`. All test code is private.
   Each public lookup gives a total answer
   (`RelationLookup`, `ColumnLookup`, `RelationPromise`, `SymbolMeaning`; extent and size ride in
   `FactForm`). No public free function: each is a method.

4. WIRE ITS DEPENDENCIES

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `CatalogService::default()` | nothing (field-less unit, Clone + Copy) | the edges compose it; callers hold `R: Catalog` |
   | `DescriptionService::default()` | nothing | the edges; callers hold `D: Description` (screen's `class_of`, project's `needs_notes`) |
   | `TermsService::default()` | nothing | the edges; callers hold `T: Terms` (execute, screen, languages) |
   | `CellsService::default()` | nothing | the edges; callers hold `C: Cells` (languages, outbound/language, execute) |

   Pass catalog and description through ProjectPopulationUseCaseImpl::new(port, stores, catalog, description, kit).
   Population consults needs_notes. Named declaration admission checks for collisions with catalog names.
   No `I: Instruments` anywhere (see Measuring below). Catalog users and per-file writers are generic. The project
   entry takes an erased writer and dispatches once per project row.
   Never built by the crate itself: a store, a scheduler, a clock, another crate's service, a global or `static`
   mutable, a singleton, an allocation on a row path. Rows go out only through the `RowWriter` a caller lends.
   The manifest declares no Cargo features. The crate uses no environment or mode switch. Unit tests use cfg(test).
   Build 139's `includes_expansions: bool` is the named `Expansions { Included, Excluded }`; `covers_own_tree_for`
   answers `TreeCoverage` in place of `bool`. Private unit tests exercise the writer.
   Swappable parts: none (every call answers one catalog element).
Programs walks the vocabulary when seeding a load. Judge calls Terms::words_of for each eligible comparison,
including repeated blocks. On an unknown word it retains the owner, ordered choices and filter span. Each caller
measures its own traversal.

5. WRITE THE TESTS (tests.tsv, 127 rows)
   Counts: 29 carried + 87 restated + 11 new = 127. Three of the new rows are the `Rows` checks of the checks crate
   (item 5b).

   | What it proves | Tests (file under src/ unless stated) | Fate |
   |---|---|---|
   | Each item writes the expected cells in order | 79 item cases use the local TableWrite mock in cases.rs | restated (79) |
   | Lookups over the four services | `every_relation_is_found_by_its_name` (restated: 78, build 139's row says 80), `a_name_no_relation_has_finds_nothing`, `function_has_four_columns`, `a_column_is_found_by_name_in_its_relation`, `a_key_column_says_which_row_it_is`, `the_engine_gives_the_files_and_the_manifests_are_the_projects` (catalog/service_test.rs); `a_column_has_its_vocabulary_and_its_keyness` (description/service_test.rs); `values_survive_their_bits` (cells/service_test.rs) | carried (7), restated (1) |
   | What each relation declares (form, extent, size, keys, scope, notes) | `the_list_names_as_many_relations_as_the_catalog_has`, `every_catalog_relation_declares_its_scope`, `every_catalog_relation_declares_whether_it_needs_notes`, `node_table_relations`, `node_table_relations_map_every_column_once`, `every_relation_declares_what_its_form_requires`, `relations_of_one_row_for_a_file`, `relations_of_rows_for_each_element` (restated: 66, build 139's row says 68), `relations_of_a_row_for_a_pair`, `relations_that_promise_a_fill_by_key`, `declared_key_columns`, `key_columns_that_are_not_their_relations_own_once`, `node_table_relations_of_the_own_tree`, `node_table_relations_of_the_embedded_segments_too` (catalog/service_test.rs) | carried (13), restated (1) |
   | A Symbol cell's meaning | `a_declaration_word_reads_as_its_text`, `a_parameter_word_reads_as_its_text`, `a_value_word_reads_as_its_text`, `the_null_word_reads_as_its_text`, `a_mapping_word_reads_as_its_text`, `a_dependency_word_reads_as_its_text`, `a_name_a_file_wrote_is_no_word`, `a_number_past_the_last_word_is_no_word` (terms/service_test.rs) | carried (8) |
   | Absence reasons | `every_reason_has_a_name_of_its_own` (terms/service_test.rs) | carried |
   | The seal | `fail_relation_defined_by_a_language` (tests/ui/) | restated; tests/compile_fail.rs runs it |
   | Restored from main | `optional capability identities round trip without weakening baseline` (description/service_test.rs) | restated |
   | Doc examples | 29 retained examples: the eight catalog operations, six catalog types and three per documented flow/lookup item | restated |
   | The catalog check (from ryoql) | `succeeds`, `fails`, `succeeds` (catalog/service_test.rs) | restated (3) |
   | Keys derived from the form | `is_key_equals_the_twelve_columns_it_replaces` (build 139's 13 less the key of a relation that left), `a_keys_only_column_is_plain` (catalog/service_test.rs) | new (2) |
   | Form and tree reading | `every_form_names_its_one_extra_fact`, `tree_reading_names_the_six_relations_the_engine_reads_from_the_tree` (catalog/service_test.rs) | new (2) |
   | Symbol meaning corners | `symbol_meaning_names_every_corner` (terms/service_test.rs) | new |
   | Cross-file names with equal hashes encode identical words despite different places | `a_cross_file_name_is_equal_ordered_and_hashed_by_its_hash` (cells/service_test.rs) | new |
   | The blanket RowWriter implementation | `typed_writer_preserves_rows_and_reports` in row_writer/interface_test.rs checks ordered rows and every retained partial report. | new |
   | No allocation per lookup | `columns_answer_a_static_slice` (tests/allocations.rs, alone in its process under `dhat::Alloc`, over all 78) | new |

   Place the item, relation-name and column-name examples on each public FlowBlock, FlowEdge, FlowMember,
   FlowStep and LookupScope item. Their five summary examples leave with describe. Put the eight catalog operation
   examples on their public trait methods, including separate form, extent and size examples on fact_form.
   Keep the six type examples on RowScope, RelationNotes, FactForm, FilledKey, NodeExtent and RelationSize.
   B5 checks each target in rustdoc’s runnable inventory.

5b. BUILD THE CHECKS CRATE (spec 5.5)
   Path `crates/ryo/crates/domain/idiomatic-sh-ryo-relations-test`, package idiomatic-sh-ryo-relations-test, library
   `ryo_relations_test`, `publish = false`, `[dependencies]` idiomatic-sh-ryo-relations only, no features. It exports one
   `pub fn` per check of spec 5.5's promises table, generic over `W: Rows<SyntaxChildRow>`, and the macro
   `ryo_relations_test::rows_cases!(<make>)`, which expands to one `#[test]` per check. It exports no fake, mock or sink
   and checks promises only. This crate runs no `rows_cases!` call: it implements no `Rows`; outbound/language runs it on
   its filler writer.

6. PROFILE (profiling.md, PATTERN.md section 9, the locked spec: spec.md section 9)
   TAKES INSTRUMENTS: none: **takes no `I: Instruments`.** Name scans borrow static data. Other scalar calls use a
   match,
      shift or slice. The caller measures traversal. A per-file fill is generic; the erased project entry dispatches
      once per project row. Keep hot project loops generic. There is no local point on a
      per-element, per-row or per-cell call). Programs walks the vocabulary when seeding a load. Judge calls
      Terms::words_of for each eligible comparison,
including repeated blocks. On an unknown word it retains the owner, ordered choices and filter span. Each caller
measures its own traversal. A kit held by a `Copy + Default` unit service that
         never
      calls it is a hollow field. Below the callers' points `ryo_relations` is measured out of process by crate
      (Callgrind `CRATE ryo_relations`).
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row or per element; measured out of process by crate
      `Catalog::name`, `columns`, `kind`, `kinds` (per relation or column, generated per item): none: per-element
      `Catalog::column_name` is per column and `Catalog::tree_reading` per plan relation.
      `Catalog::all`, `relation_named`, `column_named` (lookup by name): none: per-element
      `Catalog::is_key`, `number_of`, `relation_of`, `host_cell_kind`: none: per-element
      `Catalog::scope_of`, `fact_form`, `key_columns`: none: per-element
      `Catalog::effective_extent`, `covers_own_tree_for`: none: per-element
      `Description::class_of`, `folder_of`, `promise_of`, `provenance_of`: none:
         per-element
      `Description::vocabulary_of`: none: per-element
      `Description::needs_notes`: none: per-element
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
   BENCH: benches/performance.rs at N and 4N. Through benchmark-local inputs and the four unit services built by Default,
      exercise each Catalog, Description, Terms and Cells method and report ns-per-element, ns-per-element-4n
      and growth-percent. Compare each keyed performance/relations lock entry.
   LANDING GATE: none (no per-step point)
   MAY IMPORT: table, tree (no measure in [dependencies]); dev only: dhat =0.3.3 (the allocation test, build 139's
      counter)
   DONE WHEN: B9, I7, I8, I9

7. HOLD THE PERFORMANCE
   No perf gain's code lives here; the catalog holds the declarations these rows depend on (sheet.md section 7):

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 3, upgrades.md §7 | general relations for the benchmark query | whole fills; M49 defers demand narrowing; benchmark pack move only |
   | 4 (live): project relations only where needed | `RowScope::Project` | `scope_of` |
   | 7 (live): the plan's cut by partition | `SCOPE` | `scope_of` |
   | 12 (live): node tables never filled, filled relations at first read | `FactForm` | `fact_form` |
   | 24 (live): one provider call per file | `FactForm`, `NodeExtent` | `fact_form` |
   | 31 (live): a language publishes a fact as a relation | the `binding_resolution`, `lookup_scope` items | `RelationsItem` |
   | 39 (live): tree relations read in place as columns | `FactForm::NodeTable`, `NodeColumn` | `fact_form`, `NODE_COLUMNS` |
   | 44 (live): facts written as columns of a catalog relation | `FactForm::Filled` with `FilledKey` | `fact_form`, `key_columns` |
   | 56 (live): rule text over `token_link`, `annotation_evaluation` | those two items, declared once | their items, `columns`, `FactForm::Filled` |
   | D2 dagster Ruff suppression via noqa-ranges | one worker, disjoint PG56 groups and separate RUF100 | byte-identical rows and CPU median within paired nf139; historical 2.651 to 0.680 CPU-s |
   | D2 mention-reading replay | idiomatic-arch-digest-not-stamp-alone and idiomatic-arch-no-env-reads | identical manifests, receipts, unknowns and refusals per pass; CPU within the cell's paired NF |

   The gate runs builds/27-gate.txt in its paired image shell. For each D2 workload require the §8.4 raw
   results, all three pass pairs and that workload’s fresh reference self-floor. Compare the disjoint suppression
   groups including the separate clean RUF100 run. Each candidate median must be at most reference × (1 + NF).

   It must add no run-time cost: ordered relation and column name scans borrow static data; `columns(..)` a
   static slice (two allocations per project row today, zero after); `symbol_meaning`, `is_term`, `to_bits` `#[inline]`
   and allocation-free. Room kept for later gains: `SIZE` (in `FORM`), `KEYS`, `is_key`, `key_columns`, `declared_terms`
   stay even without a caller.
The owner binds selected Relation inputs once per compatible load and language before spread. Workers read
BoundPrograms. D1 keeps other worker-local records at first ask.
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 per crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 "$S/price-root-split.py" "$tag"` for fastapi, dagster, hono, ripgrep, root (item 9) | Integrator |
   | G3 allocator calls | `python3 "$S/price-malloc-calls.py" "$tag" "$p"` per workload | Integrator, gate |
   | Peak cells | builds/27-gate.txt paired window and comparator in I10 | gate |
   | No allocation per lookup | `cargo nextest run -p idiomatic-sh-ryo-relations` (tests/allocations.rs) | Integrator |
   | Growth per method | `cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3` | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | The crate's `benches/performance.rs` (divan, every method of the four services at N and 4N, Asymptote lock `performance/relations`) | name scans keep declaration order and allocate nothing; scalar matches and static slices meet G1/G3 | `cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3` | exits 0, three growth measures per bench; the lock holds | Builder compiles it; Integrator runs it |
   | Python provider `fillers` bench (`languages/python/benchmarks/provider/performance/fillers/bench.rs:13`, per relation ns-per-element, growth-percent) | `Relation` and `Column` keep their names; it measures the same thing; its Asymptote lock is added by benchmarks decision 5 | run by the languages' integrator line (languages/brief.md) | builds against this listing | Integrator |
   | Catalog declarations used by the growth harness | Forms and key columns match the admitted items | `cargo nextest run -p idiomatic-sh-ryo-relations` | the form and key cases in tests.tsv pass | Integrator |
   | Ruff, Oxlint, Clippy parity | every rule gives the reference linter's answers over the catalog's relations | `cd crates/ryo && benchmark-collector bench crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff && benchmark-collector bench crates/languages/idiomatic-sh-ryo-typescript/benchmarks/linters/oxlint && benchmark-collector bench crates/languages/idiomatic-sh-ryo-rust/benchmarks/linters/clippy`, then `python3 "$S/three-scores.py" "$tag"` (benchmarks/brief.md) | same PASS, FAIL, DEFERRED counts as build 139; SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | Integrator, gate |
   | 12-workload findings | findings identical to build 139 | `bash "$P/short-check.sh" "$PWD" --images "$images"` | every step PASS, exit 0 | Integrator after the domain layer, gate |
   | Bar-table window (`window-nine.sh`: quiet-nine) | the heap1, heap10 cells above | builds/27-gate.txt paired-window shell and I10 | every cell at build 139 or better beyond its NF | gate |
   | Price line by crate (Callgrind) | G1 for `ryo_relations` and the total, G3 | item 9 INTEGRATOR `PRICE_BY_CRATE=1` line; `price-malloc-calls.py` | within +0.2% / +0.5% | Integrator, gate |
   | Allocation test | `columns(..)` allocates nothing over all 78 relations | `cargo nextest run -p idiomatic-sh-ryo-relations` | `columns_answer_a_static_slice` passes | Integrator |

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
   | the `domain` spec's rules on this crate | concept 0.2.0 (each concept has `interface.rs` with one trait named for its directory, `kind-suffix` 0.2.0, `interface-shape` 0.2.0, and `service.rs`, `service-shape` 0.2.0: impls, one unit `<Dir>Service`, no `pub fn` outside an impl); `row_writer` has a private unit test and no service; `domain-dependencies`; `no-hex-folders`; `root-declares` (lib.rs only `mod` and `pub use`); `io-at-boundary`; `orphan-rust-files`; `no-default-trait-methods`; `no-runtime-fixtures`; `hollow-artifacts`; collection and item 0.1.1 (`catalog-lists-every-item`) |
   | The crate declares no Cargo features | Check the manifest in item 1 against owner decision D8. |
   | profiling rules `instruments-composed-at-edge`, `no-local-timing`; `service-takes-instruments` holds with nothing to check | (tm-entries.md:679) |

## 4. Checklist

C = the contracts folder (`$SHEETS`).

| # | Check (shortened) | How you verify it for this crate | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | `grep -n '^# \(USE CASES\|PORTS\|FACTORIES\|NO LONGER PUBLIC\)' $SHEETS/domain/relations/api.txt` shows the four in order | Builder |
| A2 | one trait per concept, named for its directory | `Catalog`, `Description`, `Terms`, `Cells` in their interface.rs; `RowWriter` in row_writer/interface.rs | Builder |
| A3 | each port declared by its user or a shared crate the sheet names | `RelationsItem`, `Term`, `RowWriter`, `Rows` (api.txt:434-496) catalog items implement RelationsItem locally; languages supply row sinks, declared here | Builder (read) |
| A4 | everything to implement a port is public | listing-diff clean: the ports' associated types, consts and types are on the listing | Builder |
| A5 | everything else private, with a reason | the 44 `SURFACE private` items are `pub(crate)`; `form/` is `pub(crate)` throughout | Builder |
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
| C7 | a fixture can implement each use case in a few lines; a test drives the crate | local sinks and the private blanket-implementation test in tests.tsv | Builder |
| D1 | spec matches namespace (`domain`) | tm-entries.md:50 `idiomatic.arch/domain@0.1.0` | Integrator (`tm check`) |
| D2 | every file a concept directory plus a primitive name | `find src -name '*.rs'` equals item 1's tree | Builder |
| D3 | each concept one trait in interface.rs, implemented in service.rs, no I/O | catalog, description, terms, cells each interface.rs + service.rs; form/ crate-private; `grep -rn 'std::fs\|std::io' src` prints nothing | Builder |
| D4 | no file over the length rule, no catch-all names | `wc -l src/catalog/service.rs src/catalog/types.rs src/form/service.rs` each under 400; Integrator's `tm check` | Builder; Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | Cargo.toml `[dependencies]` holds table, tree, strum only; sheet IMPORTS: table, tree | Builder; Integrator `cargo tree` |
| E1 | no open row in tm-entries.md section 5.15 | every row for relations is FIXED (tm-entries.md section 5.15) | Builder (read) |
| E2 | `crate-relations` and its spec entry exist at the new path | tm-entries.md:49-50 | Builder (read) |
| E3 | any rule hard-coding an old path has its new version | `catalog-lists-every-item` re-pointed (tm-entries.md:52), `grammar-lists-every-parser` line 73 | Builder (read) |
| E4 | new rules relied on are drafted | `static-domain-interfaces`, `no-cell-copies` drafted | Builder (read) |
| F1 | every live gain names a listing item that keeps it | item 6 table, rows 3, 4, 7, 12, 24, 31, 39, 44, 56 | Builder |
| F2 | hot data stays in the store; no per-cell crossing or `dyn` | ordered borrowed name scans; `columns` a static slice | Builder |
| F3 | allocation and crossing tests where the crate touches hot data | `columns_answer_a_static_slice` in tests/allocations.rs | Builder writes, Integrator runs |
| F4 | PERF names the gate cells, the bar-cell rule, G1 +0.2%, every improvement | Success table and peak table above | Builder (read) |
| G1 | every benchmark reaching this crate still builds and measures the same | item 6b: python `fillers` and the growth harness keep their names | Integrator |
| G2 | stderr keys and tracing events the gate reads still produced | n/a: OWNS none; the crate produces no stderr key or event | - |
| H1 | "Owns" is one thing | sheet.md:21 "The relation catalog: what each relation declares, down to the typed cells its rows are written in." | Builder (read) |
| H2 | L28 adds an item to the shared catalog, regenerates the language method and changes implementing languages and pack together | sheet.md section 7, Aim 3 | Builder (read) |
| H3 | Self-contained test suite | Only table and tree are Ryo dependencies. Local mocks exercise row encoding and reports; the `Rows` checks live in the checks crate. | Builder |
| H4 | Minimal public surface | Compare rustdoc using B2 and trace unmatched names in sheet.md section 5. | Builder |
| I1 | no open choice; every DONE WHEN line a command | `python3 $SHEETS/checks/check-workorders.py $SHEETS \| grep domain/relations` prints nothing | Builder |
| I2 | moves.tsv covers every file; sources real | every one of the 507 rows done as item 2; `git mv` for path-only rows | Builder |
| I3 | Trace moved tests and local implementation cases | `python3 "$SHEETS/domain/relations/test_inventory.py" --transfers-only` exits 0 for both exclusions in the local moves and tests ledgers. B5 checks the local 124-row inventory. | Builder |
| I4 | every DONE WHEN command runs as written with its expected result | item 9; `$SHEETS` defined at the top | Builder |
| I5 | contracts still compile together | the crate builds against the stub workspace with `-Dwarnings` (item 9) | Builder |
| J1 | quoted signatures match the code at their revision | read each moves.tsv source at its revision before moving | Builder |
| J2 | ledger has no trait without a fate | ledger.tsv rows for the relations traits have fates (check-ledger.py passes) | Builder (read) |
| J3 | the spec matches the listing | spec.md section 5 against the built listing (Description without `summary`, `tree_reading`, `Cells`) | Builder (read) |
| K1 | dataflow.dot matches the listing | SDK and CLI build their four selected units; each unit implements its interface | Builder (read) |
| K2 | dataflow.py passes | `python3 $SHEETS/checks/dataflow.py $SHEETS` prints no line for relations | Integrator |
| K3 | the composition probe type-checks | `idiomatic-sh-ryo-probe` cold check, 0 errors 0 warnings | Integrator |
| K4 | every moved fit operation compiles and its behavior runs | fit.rs against the listing, B3/B4/B5 and I1/I2 exercise the local implementations | Builder and Integrator |
| L1 | no language concept | `python3 $SHEETS/checks/leaks.py $SHEETS` prints no line for relations; the two one-language items of moves.tsv rows 243-246 and 279-282 absent | Builder |
| L2 | no linter or rule concept | same `leaks.py` run | Builder |
| L3 | every relation, kind, word named comes from a language | one-language relations left for their languages; `tree_reading` replaces name matches (sheet.md 5L) | Builder |
| L4 | benchmark packs only under tools/ and languages/*/benchmarks/ | the crate reads no pack (`leaks.py`, `check-graph.py`) | Builder |
| M1 | a new semantic relation family needs no contract change | a semantic family is additive catalog items | Builder (read) |
| M2 | nothing assumes a parser fills a relation | `FactForm::Filled`: any filler, a type checker included | Builder (read) |
| M3 | repository-wide answers can reach rules | `scope_of` declares project-wide relations (`RowScope`) | Builder (read) |
| M4 | a whole-program phase first could be added | no method assumes the per-file phase | Builder (read) |
| M5 | nothing semantic folded or dropped | nothing folded | Builder (read) |
| N1 | wall time (P1) in the crate's profile | I8/I9, wall seconds match the bench receipt | Integrator |
| N2 | CPU time (P2) in the crate's profile | same commands | Integrator |
| N3 | phase clocks | n/a: no phase clock in this crate | - |
| N4 | start-up | n/a: not a start-up owner | - |
| N5 | warm and one edit | n/a: does not own them | - |
| N6 | CPU samples (P6) by crate | I8/I9, positive attributed samples in each exercising workload | Integrator |
| N7 | off-CPU per point | n/a: no point; every catalog call answers one element (profiling.md:242) | - |
| N8 | call time per point | n/a: no point (profiling.md:243) | - |
| N9 | latency distribution per point | n/a: no point (profiling.md:244) | - |
| N10 | thread utilisation | n/a: runs no workers | - |
| N11 | start-up by crate (P12) | I8/I9 prints no MISSING line for ryo_relations | Integrator |
| N12 | instructions (P13) within +0.2% (G1); the `PRICE_BY_CRATE=1` command carried | item 9 INTEGRATOR price line | Integrator |
| N13 | inclusive instructions (P14) | I8/I9 (no point rows owed) | Integrator |
| N14 | simulated cache misses (P15) | I8/I9 | Integrator |
| N15 | branch mispredictions (P16) | I8/I9 | Integrator |
| N16 | hardware counters (P17), or `unsupported` | I8/I9 | Integrator |
| N17 | peak RSS (P18) | I8/I9 (the profile runs the crate's bench) | Integrator |
| N18 | peak heap (P19) | I8/I9 | Integrator |
| N19 | heap at peak by crate (P20) | I8/I9 | Integrator |
| N20 | allocator calls (P21), G3 +0.5% | I8/I9 require P21-alloc-calls for ryo_relations and I6 passes all five G3 comparisons | Integrator |
| N21 | allocated bytes (P22) | I8/I9 | Integrator |
| N22 | allocations independent of N on the per-file path | n/a: not on the per-file path (profiling.md section 3 P23 `n`); F3's `columns_answer_a_static_slice` still holds | - |
| N23 | cell crossings | n/a: touches no stored cell | - |
| N24 | retained bytes | n/a: keeps no answers past the run | - |
| N25 | page faults (P26) | I8/I9 (bench) | Integrator |
| N26 | context switches (P27) | I8/I9 (bench) | Integrator |
| N27 | CPU migrations (P28) | I8/I9 (bench) | Integrator |
| N28 | system calls by crate, 0 for domain | I8/I9 (NO_IO lists it: 0) | Integrator |
| N29 | file bytes by crate, 0 for no I/O | I8/I9 (0) | Integrator |
| N30 | kept-store size | n/a: keeps no records | - |
| N31 | session counters | n/a: feeds no session counter | - |
| N32 | node counters | n/a: counts no node runs | - |
| N33 | rows in and out per point | n/a: makes no rows at a point | - |
| N34 | outcomes per point | n/a: no point; `relation_named`'s answer is per name at load (profiling.md:269) | - |
| N35 | growth: N and 4N, three measures, Asymptote lock | BENCH line; I7 compares all three locked measures per method on both arms | Builder writes, Integrator runs |
| N36 | micro-bench covers every public method | benches/performance.rs has one bench per method of `Catalog`, `Description`, `Terms`, `Cells` | Builder |
| N37 | per-rule compile and case times | n/a: compiles no rules | - |
| N38 | binary size by crate (P39) | I8/I9 verify P39-binary-bytes per linked image | Integrator |
| N39 | compile time by crate (P40) | I8/I9 verify P40-compile-s per actual compile unit | Integrator |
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
| N54 | zero cost off | I5 and builds/27-gate.txt require G1, G4/G5 symbol checks with metered controls and G6 install/dependency receipts | Integrator, gate |
| N55 | per-step point landing-gate line | n/a: no per-step point | - |
| N56 | brief has its PROFILE item with every label and DONE WHEN | `python3 $SHEETS/checks/profiling.py static domain/relations` prints nothing | Builder |
| N57 | a crate taking the kit names `measure` in IMPORTS and MAY IMPORT | n/a: takes no kit; no measure dependency | - |
| N58 | no withdrawn profiling design | `profiling.py static` silent | Builder |
| N59 | the crate appears in every per-crate measure | I8/I9 match original raw artifacts, targets, units and components | Integrator |

The registered performance target names each bench for its trait and method. Invoke the corresponding unit
service through Default and its public interface. Cycle the same fixture inputs on each arm.

| Receiver | Methods (one bench per name) | Fixture invocation |
|---|---|---|
| Catalog | all | borrow the full catalog and consume its length |
| Catalog | name, columns, kinds, key_columns, fact_form, number_of, scope_of, tree_reading | pass each Relation from all() in declaration order |
| Catalog | column_name, kind, relation_of, is_key | pass each Column from columns(relation) |
| Catalog | relation_named, column_named | look up each declared name and a missing spelling, scoped to its relation for columns |
| Catalog | effective_extent, covers_own_tree_for | cross both expansion settings with each extent or relation |
| Catalog | host_cell_kind | pass each HostKind |
| Description | class_of, folder_of, needs_notes, promise_of, provenance_of | pass each declared Relation |
| Description | vocabulary_of | pass each Column |
| Terms | declared_terms, words_of, owner_of | consume all declared terms, or pass each WordBlock and consume its words or owner |
| Terms | is_term, symbol_meaning | pass the fixture symbols for Name, Word, Unknown and Unassigned |
| Terms | reason_name, unknown_symbol, term_symbol | pass each declared cause, reason or closed term respectively |
| Cells | to_bits, from_bits | encode each typed fixture including Name, then decode words with the six stored kinds |
| Cells | node_id, diagnostic_id | pass fixture file plus Position or ChildOrdinal respectively |
| Cells | node_file, node_position, location | extract file and position from fixture node IDs, classify placed and missing spans |

No local point emits P35. Judge and load capture their respective outcomes in the original workload records.

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-relations --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing |
| B3 | every test that reaches no stub body passes | `cargo nextest run -p idiomatic-sh-ryo-relations --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | every doctest that reaches no stub body passes | `cargo test --doc -p idiomatic-sh-ryo-relations --no-fail-fast` | none ignored; each failing doctest panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B5 | every tests.tsv test exists by name | see B5 below | prints nothing |
| B6 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-relations --all-targets -- -D warnings` | exits 0 with no warning |
| B7 | all 78 items are present | `ls crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations \| grep -c '\.rs$'` | prints 79 (78 item module files + interface.rs) |
| B8 | no layout word, no `EXTENT`/`SIZE` const, no replaced `Option` function | see B8 below | prints nothing |
| B9 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static domain/relations` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo +nightly rustdoc -p idiomatic-sh-ryo-relations --lib -- -Z unstable-options --output-format json --document-hidden-items && \
  python3 "$C/domain/relations/catalog_diff.py" target/doc/ryo_relations.json
# B5: inventory compiled tests, case-table runners, UI, doctests and the private blanket writer test.
python3 "$C/domain/relations/test_inventory.py" crates/domain/idiomatic-sh-ryo-relations
# Exit 0, silent.
status=0
# B8: none of the removed layout words, consts or Option-answering functions is back.
git grep -n -E -e 'pub struct (Bits|FactColumn|ColumnsView|Words)\b|const EXTENT|const SIZE' \
  -e 'fn (node_extent|relation_size|term_text|unknown_reason|optional_capability)\b' \
  -- crates/domain/idiomatic-sh-ryo-relations || status=$?
case "$status" in 1) ;; 0) exit 1 ;; *) exit "$status" ;; esac
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row passes against the real crates | `cargo nextest run -p idiomatic-sh-ryo-relations && python3 "$C/domain/relations/test_inventory.py" crates/domain/idiomatic-sh-ryo-relations` | passes: 79 local item cases, the service rows, tests/ui, tests/allocations.rs |
| I2 | the doctests pass | `cargo test --doc -p idiomatic-sh-ryo-relations` | passes |
| I3 | the crate imports only table, tree and strum | `cargo tree -p idiomatic-sh-ryo-relations -e normal --depth 1` | lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, strum only |
| I4 | Tastemaker passes on the crate | `tm check` | with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-relations |
| I5 | instructions within +0.2% of build 139 (G1) | see I5 below | no BREACH line (the script exits 1 when `ryo_relations`, any crate of at least 1% of build 139's total, or the total is past +0.2%; below that floor `ryo_relations` is judged inside the total) |
| I6 | allocator calls within +0.5% of build 139 (G3) | see I6 below | MALLOC delta no more than +0.5% on each and no BREACH line |
| I7 | exercise every public method with fixtures | see I7 below | both arms exit 0 and all three measures match their keyed limits for the same method, workers and sizes |
| I8 | produce the build, bench and exercising-image receipts | see I8 below | each command exits 0 with raw artifacts and by-crate.json |
| I9 | verify each four-profile set | see I9 below | silent exit 0, exact library, units, components and raw receipts per profiling.md §9.2 |
| I10 | fresh NF and paired workload gate | see I10 below | comparator exits 0, both §8.4 D2 receipts pass and §7.4 targets are met |
| I11 | `rows_cases!` passes for every implementer named in spec 5.5 | `cargo nextest run -p idiomatic-sh-ryo-language` | the implementer's generated tests pass; this crate has no `rows_cases!` call of its own |

```bash
# I5: run in the builds/26-integrate.txt pricing shell after its five three-pass paired traces.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "$tag"
done
# Exit 0 on all five: total and each eligible crate at or below +0.2%.
# I6: use the identical five paired traces and tag.
for p in fastapi dagster hono ripgrep root; do
  python3 "$S/price-malloc-calls.py" "$tag" "$p"
done
# Exit 0 on all five: each MALLOC delta at or below +0.5%.
# I7: use the matched reference and candidate manifests from the profiling.md §9.2 bench setup.
for manifest in "$REFERENCE_MANIFEST" "$CANDIDATE_MANIFEST"; do
  cargo bench --manifest-path "$manifest" -p idiomatic-sh-ryo-relations \
    --bench performance -- --sample-count 3
done
# Exit 0 per arm. Require ns-per-element, ns-per-element-4n and growth-percent for each method and its lock.
# I8: after benchmarks I18, from the integrated checkout with its collector and images.
benchmark-collector build-profile --out "$CAP/build"
# Exit 0: P39 bytes for every linked image and P40 seconds for the actual ryo_relations compile unit.
benchmark-collector profile crate:ryo_relations --by-crate --observers all --out "$CAP/bench"
# Exit 0: by-crate.json and the original crate-bench observer artifacts.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  # Exit 0: workload-specific P6-samples > 0, attributed stacks, P21-alloc-calls and raw receipts.
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/$work-zero"
  # Exit 0: matched zero-file request (empty manifest for replay) and exclusive P12-startup-ir.
done
# I9: validate each workload separately with the captured bench, zero-file and build evidence.
for work in fastapi dagster hono ripgrep root; do
  python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/$work" "$CAP/$work-zero" ryo_relations
done
# Silent exit 0. Inspect exact keys, components, units and attribution against original artifacts (§9.2).
# Reject missing images/units, zero samples, duplicate rows or any diagnostic. No relations point rows are due.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
# Exit 0 with original meter.txt, trace and raw tool artifacts.
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Silent exit 0 with the exact metered records and paired trace events.
# I10: in the builds/27-gate.txt shell after its measured self-window and candidate window.
python3 -IB "$G/gate-compare.py" "$tag" "$floor"
# Exit 0. Check individual D2 receipts from gate-outcome.md §8.4 as specified in item 7.
# Require 587 identical I001 findings, 413 M finishing Ir and 0.22 s on fastapi using upgrades.md §7.4.
# Require fastapi and dagster one-worker CPU better than reference beyond NF; record any measured §7.6 remainder.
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
