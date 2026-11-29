DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
# Work order: domain/tree (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: ryo-fmx3.1.13.23.5.5            WORKTREE: /workspaces/ryo-build/tree   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-tree
1. MOVE (moves.tsv, 112 rows: 30 path-only, 26 signature, 31 rewritten, 1 restored-main, 24 left behind) [changed: RECHECK-SHARED 29 Nov: D4, N49: was 103 rows (24 signature, 24 rewritten): the text reads to `tree_text/`, the doc examples to the two `interface.rs`, the numbering helpers to `numbering/`, `tests/points.rs`] [changed: REVIEW 29 Nov: I2: counts as the file has them; was 82 rows]
   2a207464c  language node_table/types.rs NodeTable, NodeTableBuilder      -> tree_read/file_tree/value.rs (FileTree),
                                                                             tree_write/file_tree_writer/value.rs (FileTreeWriter)   signature
   2a207464c  language node_table/types.rs KindSet, Implied, FieldCode, EmbeddedRoot, EmbeddedText, EmbeddedSpan;
              language diagnostics/types.rs DiagnosticCode..DiagnosticMetadata; language elements SyntaxAcceptance;
              relations Extent, KindBits, Flags, PropertyId, NodeColumn, elements/types.rs 5-62, ChildOrdinal  -> tree_read/types.rs   path-only
   2a207464c  relations TOKEN, IMPLIED; NO_FIELD (FieldCode), KIND_LIMIT (Count)                     -> tree_read/constants.rs
   2a207464c  node_table/service.rs: 20 reads (ordinal_of among them) -> tree_read/service.rs (impl TreeRead for FileTree); 12 writes
              -> tree_write/service.rs (impl TreeWrite for FileTreeWriter); builder/structured -> FileTree::writer/structured_writer
              and kind_codes (&[KindBits]) public inherent on FileTree; finished, classify_written_fields public inherent on
              FileTreeWriter; field_codes, parent_ids, starts, ends, classify_fields private;
              is_token -> form_of (ElementForm); decoded_of -> TokenText; property_of -> PropertyText          signature
              [changed: REVIEW 29 Nov: A5: ordinal_of a TreeRead read; kind_codes, classify_written_fields public (callers outside the crate)]
   2a207464c  node_table starts/ends + executor finish.rs:1059-1068 (by_start/by_end)   -> starting_at/ending_at, probes inside FileTree   rewritten
   2a207464c  language facts/service.rs syntax_error_rows (read only)                  -> TreeRead::diagnostics                rewritten
   2a207464c  node_table/service_test.rs; executor file_version.rs:126-149              -> tree_read/service_test.rs
   f4ae3bd802 language tests/allocation.rs                                              -> tests/allocations.rs (harness = false, alone in its process)   restored-main (restated)
              [changed: REVIEW 29 Nov: I3: was tree_read/file_tree/value_test.rs, where dhat as global allocator counts every unit test]
   2a207464c  core lint/coordinates.rs FindingCoordinates; core domain/finish fill_line_starts, place_in, LineStarts,
              FileLine, ColumnNumber, Point                       -> locate/{service,types}.rs (Locate, LocateService, Place,
                                                                    Line, LineColumn (moved down from lint); CONSIST 28 Nov, sheet 5x)   signature
   new        TreeRead/TreeWrite/Locate interface.rs, ElementForm/TokenText/PropertyText, tree_write/fixtures.rs, the three value_test.rs,
              module files (tree_read.rs, tree_write.rs, locate.rs, file_tree.rs, kinds_present.rs, file_tree_writer.rs), lib.rs, Cargo.toml
   2a207464c  language node_table/types.rs:99-122 ElementSets                         -> tree_read/types.rs, pub(crate) (decision 6)   path-only
   LEFT BEHIND node_table ByteSpan (the table's ByteSpan is the one), relations FieldId (FieldCode is the one), node_table.rs;
              core finish.rs, constants.rs, errors.rs (module file, comments only); language elements/types.rs's 18 element-table builder
              words (Numbers .. CompletionRequirement, moves.tsv rows 85-102: the tree is built by FileTreeWriter's one pass)
              [changed: REVIEW 29 Nov: I2: ElementSets is carried private (decision 6, accepted 29 Nov), not left behind; the 18 builder words named]
2. BUILD TO api.txt (198 public lines above # NO LONGER PUBLIC: USE CASES 194, PORTS 0, FACTORIES 4 (`LocateService<I>`, its `new(I)`)) [changed: RECHECK-SHARED 29 Nov: D4, N49: was 190 (186, 0, 4): `TreeText` with its impl and re-export, `TreePoint` with its variants, `From` and re-export; `LocateService`'s `Default` replaced by `new(I)`]. The built crate's
   generated listing must equal it. ElementSets is pub(crate). [changed: REVIEW 29 Nov: A3, A5, A6: NodeColumn a word in USE CASES;
   LocateService under FACTORIES; kind_codes, ordinal_of, classify_written_fields public; was 188 (185, 3, 0)]
3. MAY IMPORT: idiomatic-sh-ryo-table (Position, Offset, ByteSpan, Count, NameText only), measure (idiomatic-sh-ryo-measure: `LocateService<I>`'s kit) [changed: RECHECK-SHARED 29 Nov: N49: measure added]. Outside: memchr (the line starts of `locate/`, CONSIST 28 Nov); dev: idiomatic-sh-ryo-measure
   with features ["fixtures"] (`CountingAllocator`, the one counting allocator, settlement 4), libtest-mimic (the restated allocation
   test, `[[test]] name = "allocations", harness = false`, as main's) and divan (the bench). Feature `fixtures` = [] (the recording TreeWrite).
   [changed: REVIEW 29 Nov: I3: libtest-mimic and the [[test]] table added] [changed: RECHECK 29 Nov: N53: dhat (a heap profiler, an
   allocator counter outside the kit) out; ryo_measure's CountingAllocator in its place]
4. TESTS (tests.tsv, 23 rows [changed: RECHECK-SHARED 29 Nov: D4, N49: + `tree_enters_every_point`; was 22]): 11 carried (the tree's case rows, the E0603 doctest), 5 restated (the parent probe, main's
   allocation test at N and 4N elements, the 42 doc examples, form_of as is_token, locate's finding columns), 6 new (Send + Sync
   assertion, the recorder fixture, one test in each value_test.rs, `tree_reads_cross_no_owned_cell`). [changed: REVIEW 29 Nov: I3: was
   18 rows; the locate row counted; the three value tests named] [changed: RECHECK 29 Nov: N22, N23: the crossing test added (profiling.md
   section 6.2); main's allocation test states N and 4N]
5. PERF TO HOLD: row 33 (the writer's one pass: first half django 1.826 -> 0.703, dagster 3.878 -> 1.560) through TreeWrite's
   calls unchanged; row 22's tree half (start/end probes once per file version). Every call static, never dyn.
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells (gate-nocopy.md G1-G3): instructions in ryo_tree and in total no more than +0.2% against build 139 on fastapi,
   dagster, hono, ripgrep, root; peak at build 139 or better beyond noise; allocator calls no more than +0.5%.
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md).
6. TASTEMAKER: crate-tree, domain-tree, internal-package-allowlist (tree, allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"]) [changed: VERIFY 29 Nov: measure added, as tm-entries.md:35];
   workspace rules no-default-trait-methods (includes tree), static-domain-interfaces, no-cell-copies, test-only-features (the
   tree's `fixtures` feature only under a caller's [dev-dependencies]). No ignore of any kind. [changed: RECHECK-SHARED 29 Nov: D4 (owner: "No, no exception"): no file-length ignore; was "Two file-length ignores
   .. tree_read/service.rs (about 610 lines) and tree_write/service.rs (about 740)"; the files are split by concept (sheet 5t): `tree_text/`
   (`TreeRead`'s supertrait), each method's doc example on its trait declaration, the writer's numbering helpers in `numbering/`; every
   file under 400 lines]
   [changed: REVIEW 29 Nov: E4, D4: test-only-features listed; the two ignores stated]
7. DONE WHEN:
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-tree --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-tree -sss > /tmp/ryo_tree.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_tree /tmp/ryo_tree.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo nextest run -p idiomatic-sh-ryo-tree --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo test --doc -p idiomatic-sh-ryo-tree --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      tail -n +3 $SHEETS/domain/tree/tests.tsv | awk -F'\t' '$3 !~ / / {print $3}' | while read n; do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-tree || echo "MISSING $n"; done   prints nothing
      cargo clippy -p idiomatic-sh-ryo-tree --all-targets --features fixtures -- -D warnings   passes
      find crates/ryo/crates/domain/idiomatic-sh-ryo-tree/src -name '*.rs' -exec awk 'END { if (NR > 400) print FILENAME }' {} \;   prints nothing [changed: RECHECK-SHARED 29 Nov: D4 (owner: "No, no exception"): no file-length ignore; every file under the 400-line budget, so none needs an ignore]
      git grep -n -e 'tastemaker: ignore' -e 'tm: ignore' -- crates/ryo/crates/domain/idiomatic-sh-ryo-tree   prints nothing [changed: RECHECK-SHARED 29 Nov: D4 (owner: "No, no exception"): no file-length ignore; no ignore line]
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo nextest run -p idiomatic-sh-ryo-tree --features fixtures   passes
      cargo test --doc -p idiomatic-sh-ryo-tree   passes
      cargo tree -p idiomatic-sh-ryo-tree -e normal --depth 1   lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-measure and memchr only [changed: REVIEW 29 Nov: I4: memchr (locate/) was missing] [changed: RECHECK-SHARED 29 Nov: N49: measure added]
      (cd crates/ryo && tm check)   with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-tree
      git grep -n -E 'NodeTable(Builder)?\b|node_table::' -- crates/ryo   prints nothing
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py $GATE_TAG || echo "BREACH $p"; done   prints no BREACH line, and each run's `CRATE ryo_tree` line shows delta no more than +0.2% or `below floor` ($GATE_TAG: the tag of the integrator's price-line-run, gate-nocopy.md G1 step 1; run by the integrator) [changed: REVIEW 29 Nov: I1: was the prose line "price-root-split.py by crate ..."]
8. DO NOT: add a public item or method not on api.txt (ElementSets included); give TreeRead/TreeWrite a default body or a
   dyn use; add an errors.rs; hand out a raw &[u16]/&[u32] column publicly; reallocate a reused FileTree's columns per file;
   remove a contract; add a file-length ignore or any other ignore [changed: RECHECK-SHARED 29 Nov: D4 (owner: "No, no exception"): no file-length ignore; was "other than the two of item 6"].
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/2-tree.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `LocateService::new` (`I: ryo_measure::instruments::interface::Instruments`, generic): `Locate` is crossed per file (`next_file`, the line-start fill) [changed: RECHECK-SHARED 29 Nov: N49: was "none"; owner finding in recheck/domain-tree.md]; `FileTree`, `FileTreeWriter` take none: **they take no `I: Instruments`.** Every call of `TreeRead` and `TreeWrite` is per element and `Locate::place_of` is per finding row (B rule 4: no point). The calls made once per file or per worker (`default`, `writer`, `finished`, `classify_written_fields`, `next_file`) are made by a service that holds the kit (the language's walk, execute, project), and a point at that call site measures exactly the same span; giving the values a kit would make `FileTree` generic in nine languages, operators and the screen for no extra reading, and a kit the crate never calls is a hollow field. Below those points `ryo_tree` is measured out of process by crate (Callgrind `CRATE ryo_tree`, perf, heap, allocator calls). (its once-per-file work is called by services that hold the kit, which place the point at the call)
   POINTS: `tree.locate.next_file` (`NextFile`); `tree.locate.line_starts` (`LineStarts`): both once per file, in `LocateService` [changed: RECHECK-SHARED 29 Nov: N49: was "none"]
   OUTCOMES: none (no answer worth counting: `place_of`'s `Place::Missing` is per row)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      `TreeRead` on `FileTree` (`kind_of`, `parent_of`, `span_of`, `children_of`, `form_of`, `decoded_of`, `property_of`, `ordinal_of`, ..): none: per-element
      `TreeWrite` on `FileTreeWriter` (`enter_node`, `token`, `leave_node`, `enter_implied_node`, ..): none: per-element
      `starting_at` / `ending_at` and the start/end probes: none: per-row
      the probes' build, once per file version (today lazily inside the first keyed read): none: per-row
      `KindSet` (an enclosing column's kinds): none: per-element
      `ElementSets` (private, one cache line per element): none: per-element
      `Locate::place_of` (`FindingCoordinates::at`): none: per-row
      the line starts, filled on a file's first `place_of` (`fill_line_starts`): once per file: the point `tree.locate.line_starts` [changed: RECHECK-SHARED 29 Nov: N49: was "none: per-row"; the per-row search after the fill carries none]
   SWAPPABLE PARTS: swap the tree (a second `TreeRead`/`TreeWrite` backend, e.g. kinds present only, for a scr -> already generic at every reader (`ryo_screen::ScreenFile::Tree: ryo_tree::TreeRead`, operators' `PlanInputs::T
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public constructors (`FileTree::default`, `FileTree::writer`, `LocateService::new(InstrumentsOff::new())` [changed: RECHECK-SHARED 29 Nov: N49: was `LocateService::default`; "no `new` takes a kit"] and its `fixtures`: `tree/write` and `tree/read` (the one-pass write ending in `finished`, and the pre-order read of a fixture tree), plus one bench per method of `TreeRead` (`tree_read/<method>`, 23), `TreeWrite` (`tree_write/<method>`, 12) and `Locate` (`locate/place_of`, `locate/next_file`), each at N and 4N elements printing ns-per-element, ns-per-element-4n, growth-percent [changed: RECHECK 29 Nov: N36: every public use case and service method covered; was `tree/write` and `tree/read` only] [changed: SIMPLER 29 Nov: owner "simplify it"]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure, `LocateService<I>`'s kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments for `tree_enters_every_point`; CountingAllocator, item 3) [changed: RECHECK-SHARED 29 Nov: N49: was "nothing in [dependencies] (the crate takes no kit)"] [changed: SIMPLER 29 Nov: owner "simplify it"]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-tree --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_tree --by-crate --observers all --out /tmp/ryo_tree-profile   exits 0 and writes /tmp/ryo_tree-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/tree && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_tree-profile --crate ryo_tree   prints nothing
DECIDED: none open (decisions 1-5 made 28 Nov)
```

`$SHEETS` is `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision, read with `git -C .. show "REV:PATH"`.
