DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `impl Clone` for `HostedRelation` and `HostedColumn` (the tip's derives); the `kinds!` rows are outbound/language's claim.
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M8 `Relation` values resolved at each worker's binding. Each is stated in the sheet's decision (its MOVE line) and the listing.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): no change to build: `Description`'s callers are screen and project (their CALLS lines); the api.txt tag says so.
Owner, 29 Nov, on describe: "crate? delete both." (bead ryo-fmx3.1.13.23.4.131): `Description::summary`, `Holds` and each relation item's `summary()` go; the moves.tsv, tests.tsv and api.txt lines that say `dropped: "crate? delete both."` are the instruction, and override any count or line below that still names them.
# Work order: domain/relations (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: ryo-fmx3.1.13.23.5.7            WORKTREE: /workspaces/ryo-build/relations   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-relations
1. MOVE (moves.tsv, 467 rows: 197 path-only, 180 signature, 39 rewritten, 3 restored-main, 48 left behind) [changed: REVIEW 29 Nov: J3: counts recounted after LEAK 29 Nov and this review] [changed: RECHECK 29 Nov: N53: + tests/allocations.rs, the last row]
   2a207464c  relations/src/domain/relations/collections/relations/** (78 items x {module, item.rs, item_test.rs, constants.rs}; LEAK 29 Nov: the two one-language relations are left behind for their languages, module files included)
                                                   -> src/catalog/collections/relations/**      item.rs path-only; item_test.rs
                                                                                                 through TableWrite::row and TableRead::cell (VERIFY 29 Nov: was [CellWord; N]); constants.rs name, column_name pub(crate), summary() dropped
   2a207464c  collections/relations/interface.rs   -> catalog/collections/relations/interface.rs  signature (Words: CellWord, static
                                                                                                   columns, TreeColumn, FORM carries extent/size)
   2a207464c  relations/types.rs, constants.rs, service.rs, catalog/*, terms/*, answers/*, labels/types.rs, the six *_kind types
                                                   -> catalog/, description/, terms/, cells/, row_writer/ by concept (43 free
                                                      functions become methods of Catalog 18, Description 10, Terms 8, Cells 7;
                                                      now Catalog 19 with tree_reading, Description 9 without summary)
   2a207464c  is_key                               -> Catalog::is_key derived from FORM, never KEYS      rewritten
   f4ae3bd802 relations service.rs capability_lookups 176-191, is_declaring 199-210, service_test.rs 114-119
                                                   -> description/service.rs, description/service_test.rs   restored-main (decision 4)
   2a207464c  values descriptions/types.rs 124-176, values hosted/types.rs, values hosted/service.rs kind_of,
              sdk host/types.rs HostRelationName   -> catalog/types.rs, Catalog::host_cell_kind   (review B1; HostedRelation folded)
   2a207464c  language tests/ui/fail_relation_defined_by_a_language.{rs,stderr}  -> tests/ui/        (the seal's test, beside the trait)
   2a207464c  catalog/service.rs 170-364, catalog/types.rs 62-185 (relation_row!), is_key
                                                   -> form/service.rs: the crate-private concept form/ (interface.rs
                                                      `pub(crate) trait Form`, service.rs `FormService`); CatalogService answers
                                                      fact_form, scope_of, key_columns, is_key, effective_extent,
                                                      covers_own_tree_for and tree_reading through it ([changed: REVIEW 29 Nov: D4: catalog/service.rs
                                                      would hold about 650 lines, over the 400-line file-length budget])
   2a207464c  values descriptions/types.rs 124-176, hosted/types.rs, sdk host/types.rs
                                                   -> description/types.rs (not catalog/types.rs: [changed: REVIEW 29 Nov: D4: about 440 lines there])
   new        tree_reading: one match in form/service.rs over Relation (SyntaxTree, SemanticSyntax -> Nodes; SyntaxChild,
              SemanticChild -> Edges; SourceLocation -> Places; TokenLink -> TokenLinks; every other -> Filled) [changed: REVIEW 29 Nov: I1]
   new        Catalog/Description/Terms/Cells interface.rs, the four unit services, ColumnLookup, RelationLookup, KindColumn,
              RelationPromise, Expansions, TreeCoverage, TreeColumn, SymbolMeaning, DeclaredTerm, row_writer/fixtures(.rs,/contract.rs),
              module files
   LEFT BEHIND to table: Offset, Position, Half, Count, Span, CellKind, NameText; to tree: Extent, KindBits, Flags, FieldId,
              PropertyId, NodeColumn, ChildOrdinal, TOKEN, NO_FIELD, IMPLIED, KIND_LIMIT, elements/types.rs; to language: Bytes,
              NameNote, kinds!; gone: Bits (CellWord), Words, FactColumn, ColumnsView, fixtures.rs, the tip's empty capability_lookups,
              the nu-hex domain/ module files
2. BUILD TO api.txt (399 public lines above # NO LONGER PUBLIC: 342 USE CASES, 33 PORTS, 24 FACTORIES [changed: REVIEW 29 Nov: J3: recounted; was
   388]). The built crate's generated listing must equal it. The 52 `SURFACE private` lines are pub(crate),
   among them the 20 name constants, DIAGNOSTIC_BASE, CROSS_FILE, CROSS_PLACE, five collection macros and the 78 declaration
   macros. The crate-private concept form/ (interface.rs, service.rs) is not on the listing (pub(crate) throughout). src/lib.rs re-exports flat, and each item module as `<module>`.
3. MAY IMPORT: idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree. Outside: strum. Dev: idiomatic-sh-ryo-measure ([changed: RECHECK-SHARED 29 Nov: O3: no feature: `CountingAllocator` is in the crate proper; was with features ["fixtures"]]), idiomatic-sh-ryo-table with features ["fixtures"] (the `CountingStore` the 79 item tests write through and read back; listed by test-only-features) [changed: VERIFY 29 Nov: no-cell-copies]
   (`CountingAllocator`, the one counting allocator, settlement 4: tests/allocations.rs only), divan (the bench).
   [changed: RECHECK 29 Nov: N53, N36: was an unnamed counting allocator in a unit test file]
4. TESTS (tests.tsv, 123 rows): 32 carried (8 relations rows split catalog 6 / description 1 / cells 1, 14 catalog rows, 8 terms
   rows, 1 answers row, the seal), 84 restated (79 item case rows written through `TableWrite::row` on ryo_table's fixture `CountingStore` and compared cell by cell through `TableRead::cell` [changed: VERIFY 29 Nov: was "as [CellWord; N]": no-cell-copies has no test exemption], the main capability round trip, the
   doctests), 7 new (is_key equals the 13, a KEYS-only column is Plain, columns allocate nothing, every form names its one extra
   fact, symbol_meaning's four corners, the RowWriter contract cases outbound/language's writer must pass, tree_reading names
   the six relations read from the tree) [changed: REVIEW 29 Nov: I3, J3: tree_reading's row added; counts after LEAK 29 Nov].
5. PERF TO HOLD: no gain's code lives here; the declarations rows 3, 4, 7, 12, 24, 31, 39, 44, 56 depend on are kept (sheet 7).
   [changed: RECHECK 29 Nov: F1: row 56 added (perf-gains.tsv names domain/relations: rule text over `token_link`, `annotation_evaluation`)]
   It must add no run-time cost: every lookup a compile-time match on a unit service held generically; columns(..) a static
   slice (two allocations per project row today: zero after); symbol_meaning, is_term, to_bits #[inline], allocation-free.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells (gate-nocopy.md G1-G3): instructions in ryo_relations and in total no more than +0.2% against build 139 on
   fastapi, dagster, hono, ripgrep, root; peak at build 139 or better beyond noise; allocator calls no more than +0.5%.
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md); row 3's regression (open ryo-fmx3.1.16.13) is not restored here.
6. TASTEMAKER: crate-relations, domain-relations (contracts = ["row_writer"]), internal-package-allowlist (allowed-packages =
   ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-tree"]), catalog-lists-every-item (re-point of line 72: collection
   catalog/collections/relations.rs, catalog catalog/service.rs), grammar-lists-every-parser (relations words at
   catalog/constants.rs; line 73); workspace rules no-default-trait-methods (includes relations), static-domain-interfaces,
   no-cell-copies. nu-hex-relations is replaced by domain-relations.
   test-only-features lists `idiomatic-sh-ryo-relations/fixtures` (the row_writer sink and contract cases stay out of release)
   [changed: REVIEW 29 Nov: E4: the tm-entries.md 6 entry names only the store's and the table's features; the reconcile pass adds
   this one; the domain-relations description also names the crate-private concept form/]
7. DONE WHEN:
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-relations --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-relations -sss > /tmp/ryo_relations.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_relations /tmp/ryo_relations.api   prints nothing (CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations) [changed: REVIEW 29 Nov: I4: the "rustdoc JSON may stand in" alternative removed: one command]
      cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo test --doc -p idiomatic-sh-ryo-relations --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      tail -n +3 $SHEETS/domain/relations/tests.tsv | cut -f3 | sed 's/^[a-z_]*: //' | grep -v ' (' | while read n; do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-relations || echo "MISSING $n"; done   prints nothing
      cargo clippy -p idiomatic-sh-ryo-relations --all-targets --features fixtures -- -D warnings   passes
      ls crates/ryo/crates/domain/idiomatic-sh-ryo-relations/src/catalog/collections/relations | grep -c '\.rs$'   prints 79 (78 item module files + interface.rs) [changed: REVIEW 29 Nov: I4: was 81; LEAK 29 Nov left two for the languages]
      git grep -n -E 'pub struct (Bits|FactColumn|ColumnsView|Words)\b|const EXTENT|const SIZE|fn (node_extent|relation_size|term_text|unknown_reason|optional_capability)\b' -- crates/ryo/crates/domain/idiomatic-sh-ryo-relations   prints nothing
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo nextest run -p idiomatic-sh-ryo-relations --features fixtures   passes (79 item rows, the service rows, tests/ui) [changed: REVIEW 29 Nov: I4: 79 since LEAK 29 Nov]
      cargo test --doc -p idiomatic-sh-ryo-relations   passes
      cargo tree -p idiomatic-sh-ryo-relations -e normal --depth 1   lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, strum only
      (cd crates/ryo && tm check)   with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-relations
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py $(git rev-parse HEAD) || echo "BREACH $p"; done   prints no BREACH line (the script exits 1 when `ryo_relations`, any crate of at least 1% of build 139's total, or the total is past +0.2%; below that floor `ryo_relations` is judged inside the total; run by the integrator after gate-nocopy.md G1 step 1 has traced HEAD) [changed: REVIEW 29 Nov: I1: was the prose line "price-root-split.py by crate ..."]
8. DO NOT: add a public item not on api.txt; read KEYS in is_key; answer Option from any public call; make a catalog call
   dyn; let any function allocate per call on a row path; drop a [perf] declaration (FORM, NODE_COLUMNS, KEYS, key_columns,
   declared_terms) for having no caller; keep a public free function (every one is a method); remove a contract.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/4-relations.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: none: **takes no `I: Instruments`.** The catalog is pure data and compile-time code: every method answers one element of the closed catalog (a relation, a column, a cell kind, a term, a cell) with one `match` arm, a shift or a static slice, so the call is a few instructions that inline into the caller (B rule 4: no point on a per-element, per-row or per-cell call). The two calls that walk a list (`declared_terms`, `words_of`) run once per run or per word block, inside a caller that holds the kit, and a point at that call site measures exactly that span. A kit held by a `Copy + Default` unit service that never calls it is a hollow field. Below the callers' points `ryo_relations` is measured out of process by crate (Callgrind `CRATE ryo_relations`). (its once-per-file work is called by services that hold the kit, which place the point at the call)
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      `Catalog::name`, `columns`, `kind`, `kinds` (per relation or column, generated per item): none: per-element
      `Catalog::all`, `relation_named`, `column_named` (lookup by name): none: per-element
      `Catalog::is_key`, `number_of`, `relation_of`, `host_cell_kind`, `kind_column`: none: per-element
      `Catalog::scope_of`, `fact_form`, `key_columns`: none: per-element
      `Catalog::effective_extent`, `covers_own_tree_for`: none: per-element
      `Description::class_of`, `folder_of`, `promise_of`, `provenance_of`, `is_declaring`, `kind_name`: none: per-element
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
   BENCH: benches/performance.rs (divan, harness = false) through the four unit services built by `Default` (no `new` takes a kit: the crate takes none) and its `fixtures`: one bench per method of `Catalog`, `Description`, `Terms` and `Cells`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent [changed: RECHECK 29 Nov: N36: `Cells` added (every public use case and service method); was "through the crate's public `new` with `Kit::all_off()`", which no service here has]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: nothing in [dependencies] (the crate takes no kit); dev only: idiomatic-sh-ryo-measure (CountingAllocator, item 3; no feature: it is in the crate proper) [changed: RECHECK-SHARED 29 Nov: O3: was with features ["fixtures"]]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-relations --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_relations --by-crate --observers all --out /tmp/ryo_relations-profile   exits 0 and writes /tmp/ryo_relations-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/relations && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_relations-profile --crate ryo_relations   prints nothing
DECIDED: DECISIONS.md 4.1, accepted 29 Nov (owner: accept all picks for now): the 12 layout words and NameText move down; Symbol, NO_SYMBOL, TextHash, Rows, RowWriter stay; DECISIONS.md 4.1, sheet decision 1
DECIDED: DECISIONS.md 4.2, accepted 29 Nov (owner: accept all picks for now): form, extent, size, keys stay here; is_key derived from the form, never KEYS; DECISIONS.md 4.2, sheet decision 2
DECIDED: DECISIONS.md 4.3, accepted 29 Nov (owner: accept all picks for now): restore capability_relation and is_declaring from main with the round-trip row; DECISIONS.md 4.3, sheet decision 4
```

`$SHEETS` is `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision, read with `git -C .. show "REV:PATH"`.
