DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
# Work order: domain/tree (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-tree
1. MOVE (moves.tsv, 82 rows: 29 path-only, 24 signature, 21 rewritten, 1 restored-main, 7 left behind)
   2a207464c  language node_table/types.rs NodeTable, NodeTableBuilder      -> tree_read/file_tree/value.rs (FileTree),
                                                                             tree_write/file_tree_writer/value.rs (FileTreeWriter)   signature
   2a207464c  language node_table/types.rs KindSet, Implied, FieldCode, EmbeddedRoot, EmbeddedText, EmbeddedSpan;
              language diagnostics/types.rs DiagnosticCode..DiagnosticMetadata; language elements SyntaxAcceptance;
              relations Extent, KindBits, Flags, PropertyId, NodeColumn, elements/types.rs 5-62, ChildOrdinal  -> tree_read/types.rs   path-only
   2a207464c  relations TOKEN, IMPLIED; NO_FIELD (FieldCode), KIND_LIMIT (Count)                     -> tree_read/constants.rs
   2a207464c  node_table/service.rs: 19 reads -> tree_read/service.rs (impl TreeRead for FileTree); 12 writes -> tree_write/service.rs
              (impl TreeWrite for FileTreeWriter); builder/structured -> FileTree::writer/structured_writer; finished,
              classify_written_fields -> FileTreeWriter; kind_codes (&[KindBits]), ordinal_of, field_codes, parent_ids private;
              is_token -> form_of (ElementForm); decoded_of -> TokenText; property_of -> PropertyText          signature
   2a207464c  node_table starts/ends + executor finish.rs:1059-1068 (by_start/by_end)   -> starting_at/ending_at, probes inside FileTree   rewritten
   2a207464c  language facts/service.rs syntax_error_rows (read only)                  -> TreeRead::diagnostics                rewritten
   2a207464c  node_table/service_test.rs; executor file_version.rs:126-149              -> tree_read/service_test.rs
   f4ae3bd802 language tests/allocation.rs                                              -> tree_read/file_tree/value_test.rs    restored-main (restated)
   2a207464c  core lint/coordinates.rs FindingCoordinates; core domain/finish fill_line_starts, place_in, LineStarts,
              FileLine, ColumnNumber, Point                       -> locate/{service,types}.rs (Locate, LocateService, Place,
                                                                    Line, LineColumn (moved down from lint); CONSIST 28 Nov, sheet 5x)   signature
   new        TreeRead/TreeWrite interface.rs, ElementForm/TokenText/PropertyText, tree_write/fixtures.rs, value tests, module files
   LEFT BEHIND node_table ByteSpan (the table's ByteSpan is the one), relations FieldId (FieldCode is the one), node_table.rs,
              ElementSets (no line on any listing; recorded for the sheet); core finish.rs, constants.rs, errors.rs (module file, comments only)
2. BUILD TO api.txt (188 public lines above # NO LONGER PUBLIC: USE CASES 185 (20 of them `locate/`, CONSIST 28 Nov), PORTS 3, FACTORIES 0). The built crate's
   generated listing must equal it. kind_codes, ordinal_of, classify_written_fields are pub(crate).
3. MAY IMPORT: idiomatic-sh-ryo-table (Position, Offset, ByteSpan, Count, NameText only). Outside: memchr (the line starts of `locate/`, CONSIST 28 Nov); dev: dhat (the
   restated allocation test, as main's). Feature `fixtures` = [] (the recording TreeWrite).
4. TESTS (tests.tsv, 18 rows): 11 carried (the tree's case rows, the E0603 doctest), 4 restated (the parent probe, main's
   allocation test, the 42 doc examples, form_of as is_token), 2 new (Send + Sync assertion, the recorder fixture).
5. PERF TO HOLD: row 33 (the writer's one pass: first half django 1.826 -> 0.703, dagster 3.878 -> 1.560) through TreeWrite's
   calls unchanged; row 22's tree half (start/end probes once per file version). Every call static, never dyn.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells (gate-nocopy.md G1-G3): instructions in ryo_tree and in total no more than +0.2% against build 139 on fastapi,
   dagster, hono, ripgrep, root; peak at build 139 or better beyond noise; allocator calls no more than +0.5%.
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER: crate-tree, domain-tree, internal-package-allowlist (tree, allowed-packages = ["idiomatic-sh-ryo-table"]);
   workspace rules no-default-trait-methods (includes tree), static-domain-interfaces, no-cell-copies.
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-tree -sss > /tmp/ryo_tree.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_tree /tmp/ryo_tree.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo nextest run -p idiomatic-sh-ryo-tree --features fixtures   passes
   cargo test --doc -p idiomatic-sh-ryo-tree   passes
   tail -n +3 $SHEETS/domain/tree/tests.tsv | awk -F'\t' '$3 !~ / / {print $3}' | while read n; do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-tree || echo "MISSING $n"; done   prints nothing
   cargo clippy -p idiomatic-sh-ryo-tree --all-targets --features fixtures -- -D warnings   passes
   cargo tree -p idiomatic-sh-ryo-tree -e normal --depth 1   lists idiomatic-sh-ryo-table only
   (cd crates/ryo && tm check)   with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-tree
   git grep -n -E 'NodeTable(Builder)?\b|node_table::' -- crates/ryo   prints nothing
   price-root-split.py by crate (gate-nocopy.md G1): ryo_tree no more than +0.2%   (run by the integrator)
8. DO NOT: add a public item or method not on api.txt (ElementSets included); give TreeRead/TreeWrite a default body or a
   dyn use; add an errors.rs; hand out a raw &[u16]/&[u32] column publicly; reallocate a reused FileTree's columns per file;
   remove a contract.
DECIDED: none open (decisions 1-5 made 28 Nov)
```

`$SHEETS` is `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision, read with `git -C .. show "REV:PATH"`.
