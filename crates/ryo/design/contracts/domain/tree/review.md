# domain/tree: re-review against REVIEW-CHECKLIST.md (29 Nov 2026, bead ryo-fmx3.1.13.23.4.142)

Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M24, M43), checks/review-prechecks.md, dataflow.md, leaks.md,
gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, perf-gains.tsv, and this crate's sheet.md, api.txt,
summary.md, brief.md, moves.tsv, tests.tsv. Code read with `git show` at 2a207464c (build 139) and f4ae3bd802 (main).

Scripts run (from a scratch copy of the contracts folder, so no shared output file was rewritten): check-plain,
check-types, check-quotes, check-graph, check-di, check-files, check-workorders, coverage, tests-coverage, leaks,
dataflow, decisions, plus check-ledger for J2. Before the revision the only finding for this crate was check-workorders
(brief.md:52). After it, none of the twelve prints a line for domain/tree (re-run on a fresh copy after every edit).
The other lines those scripts now print belong to other crates' edits in progress (check-types `LanguageNumber`,
dataflow's scheduler and path rows, leaks in relations' brief, decisions numbering in screen, store and corpus,
coverage's `bench_support.rs` claimed by execute and scheduler).

Not run, as the brief says: checks/stub-workspace.py and cargo. A4, A5, B4, I5 and K3 are judged from the last
stub-compile.md result (29 Nov rerun: 0 errors, 0 warnings; the tree stub at
/workspaces/idiomatic-target/ryo-contract-stubs/idiomatic-sh-ryo-tree read too) and from reading the code. The changes
below only add things: 4 public lines, 7 lines moved between sections, nothing removed that another listing names. The
reconcile pass re-runs the stub compile and the probe.

## The table

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | none | PASS (api.txt:54, 254, 257, 267) |
| A2 use cases are interfaces; nothing public but what is reached | PASS: a domain crate's USE CASES holds concept interfaces. PATTERN.md section 2 says `interface.rs` holds one trait with any number of methods, and `use-case-methods` is a nu-hex rule, which the `domain` spec does not place. Every public word is reached from these signatures or named by another listing: outbound/language for 30, relations for ChildOrdinal, FieldCode, PropertyId, KindBits and NodeColumn, operators for KindSet and NodeColumn, lint for Place, Line and LineColumn, corpus for PlaceBytes (found with grep over every api.txt) | none | PASS |
| A3 each port declared by its user | FAIL: `NodeColumn` sat under PORTS (old api.txt:242). It is no port: tree neither uses it nor implements it. It is a word that relations and operators name | moved to USE CASES beside the other shared words; PORTS reads "none" | PASS (api.txt:234-236, 255) |
| A4 an implementer has everything | FAIL: the language listing relies on the tree's inherent calls (outbound/language api.txt:11-13; `WalkUseCase::walk` hands over `&mut FileTreeWriter`, :53), but `kind_codes` and `classify_written_fields` were private. Operators read `NodeColumn::Ordinal` through `PlanInputs::Tree: TreeRead`, which had no `ordinal_of`. The stub compile passed only because no listing names a call body | see A5 | PASS: stub-compile.md 0/0 for the rest; the reconcile re-runs it |
| A5 everything else private, with a true reason | FAIL: old api.txt:255-257 made `kind_codes`, `ordinal_of` and `classify_written_fields` private, saying "no caller or implementer outside the crate needs it". That is false at 2a207464c. `kind_codes` is read by language walk/numbered.rs:151, :256 and by the parse fixtures frozen.rs:191, routes.rs:114 and walked.rs:48. `ordinal_of` is read by executor finish.rs:930, view_choice.rs:84, language numbered.rs:285, go walked/syntax.rs:165, typescript reading.rs:211, and python and html tests. `classify_written_fields` is called by go walk/contract.rs:80 | `ordinal_of` is a `TreeRead` read (api.txt:78, impl line :130), the tip's free function made a method like the other 19 (service.rs:1045, quote in sheet 5a). `kind_codes` (:106) and `classify_written_fields` (:133) are public inherent calls again, as decision 5 had them. NO LONGER PUBLIC keeps only `ElementSets` (decision 6) | PASS |
| A6 one factory per adapter, only edges call it | FAIL: `LocateService` (the one implementation of `Locate`, made by `Default`) sat in USE CASES, and FACTORIES read "none: an edge builds nothing here" | moved `LocateService`, its `Locate` impl, its `Default` and its `pub use` to FACTORIES, as relations' unit services are. That execute and project hold one each is dataflow.md D14, accepted 29 Nov (see Needs other crates 3) | PASS (api.txt:257-262) |
| A7 the built API equals api.txt | PASS: the DONE WHEN line `cargo public-api ... listing-diff.py ryo_tree` (brief.md:58) | none | PASS |
| B1 no Option | PASS (check-plain: 0) | none | PASS |
| B2 no bare primitives | PASS (check-plain: 0; `KindSet(pub [u64; 4])`, `PlaceBytes(pub &[u8])` and `DiagnosticCode(pub &'static str)` are newtype definitions) | none | PASS |
| B3 one definition per concept | PASS (check-types: no tree type defined twice) | none | PASS |
| B4 variants and fields listed | PASS (stub-compile.md: 0/0; ElementOrigin, NodeColumn and the rest list their variants, and Diagnostic, DiagnosticMetadata and the embedded words list their fields) | none | PASS |
| B5 no layout word in a signature | PASS: `kind_codes -> &[KindBits]` is the one column, typed, kept by decision 5 (owner, made 28 Nov). `NodeColumn` names a relation's column, a query word, not storage. `KindsPresent`'s words are private | none | PASS |
| C1 long-lived dependencies through `new` | PASS: no service holds a collaborator (`LocateService` holds only its line starts) | none | PASS |
| C2 no store across a method | PASS (check-di: nothing for tree) | none | PASS |
| C3 methods take what they act on | PASS: reads take a Position or Offset; writes take the element; `place_of` takes the bytes and the offset, as the tip's `at(source, offset)` | none | PASS |
| C4 generic injection, Env past three | PASS: nothing injected | none | PASS |
| C5 `dyn` only at a boundary | PASS: none; `TreeRead` has generic methods, so it cannot be `dyn` | none | PASS |
| C6 only edges name concrete types | PASS for this crate: it names no implementation of another crate | none (execute and project: Needs other crates 3) | PASS |
| C7 fixture in a few lines; a test through fakes | PASS: the recording `TreeWrite` (tree_write/fixtures.rs) and `a_recorded_walk_replays_its_calls`; reads use the real `FileTree` (pure, cheap) | none | PASS |
| D1 spec matches namespace | PASS: `domain-tree` places `idiomatic.arch/domain` (tm-entries.md:32) | none | PASS |
| D2 files named by primitive | PASS (check-files: nothing for tree) | after the revision a prose mention of the test binary's path was read as a src file; reworded (sheet.md:314) | PASS |
| D3 one trait per concept in interface.rs, impl in service.rs, no I/O | PASS: tree_read, tree_write and locate each have interface.rs and service.rs; values carry only their own calls | none | PASS |
| D4 no file over the length rule | FAIL: tree_read/service.rs (about 610 lines) and tree_write/service.rs (about 740) go over `file-length`'s 400, and the work order said nothing. The builder would choose between an ignore and a split. The tip's node_table/service.rs carries `// ignore: idiomatic.arch/file-length - ...` (service.rs:1) | moves.tsv rows 18 and 19 give each file's ignore line, reworded from the tip's with the reason the file is one concept. brief item 6 lists the two and DO NOT forbids any other. The sheet's 5t names them | PASS |
| D5 imports allowed; IMPORTS equals MAY IMPORT | PASS (check-graph: 0; sheet IMPORTS: table = brief MAY IMPORT) | the outside crates are stated under IMPORTS (sheet.md:355) | PASS |
| E1 no open tm-violations row | PASS: V61 and V84 FIXED (tm-violations.md:141, 164) | none | PASS |
| E2 crate entry and spec entry at the new path | PASS: crate-tree and domain-tree at crates/domain/idiomatic-sh-ryo-tree (tm-entries.md:31-32); the description still says "two concepts" | none here (Needs other crates 1) | PASS |
| E3 old-path rules re-pointed | PASS: no-default-trait-methods includes the tree's new path (tm-entries.md table row 42); the tip's crate-language entry that covered node_table is re-pointed with the language | none | PASS |
| E4 every relied-on rule drafted | FAIL: the crate has a test-only `fixtures` feature (the recording TreeWrite), but brief item 6 did not list `test-only-features`, and that rule's `features` list (tm-entries.md 6a) names only the store's and the table's | brief item 6 lists it; adding `idiomatic-sh-ryo-tree/fixtures` to the rule's list is Needs other crates 1 | PASS for this crate's sheets; the rule line waits for the reconcile |
| F1 every live gain names its item | PASS: row 33 maps to `TreeWrite`'s calls, row 22's tree half to `starting_at` and `ending_at` (sheet section 7) | none | PASS |
| F2 hot data stays put | PASS: every read borrows (`&[Position]`, `&KindsPresent`, `&[KindBits]`); no owned list crosses; no `dyn` | none | PASS |
| F3 allocation tests where hot data is touched | FAIL: the restated allocation test was placed in src/tree_read/file_tree/value_test.rs. There `dhat` as the global allocator counts every unit test of the crate running beside it, so "alone in its process" could not hold | moved to the crate's own test binary (`[[test]] name = "allocations"`, harness = false, one libtest-mimic trial, as main's and as table's): moves.tsv row 43, tests.tsv row 14, Cargo.toml row, sheet 5t and 6 | PASS |
| F4 PERF TO HOLD | PASS: brief item 5 names the gate cells (G1 on fastapi, dagster, hono, ripgrep, root; G2; G3), the bar-cell rule in full, G1 +0.2%, and "EXPECTED IMPROVEMENTS: none of its own"; gate-outcome.md assigns tree none. The +0.5% there is G3's, which gate-outcome.md leaves unchanged | none | PASS |
| G1 benchmarks still build and measure the same | PASS: python `fillers` uses `FileTree::default` and `TreeRead::element_count` (sheet 8; benchmarks/sheet.md:343) | none | PASS |
| G2 stderr keys and tracing kept | PASS: the tree emits none | none | PASS |
| H1 Owns is one thing, without "and" | FAIL: "The syntax tree of one file: ..., and the one-pass writer ...", with `locate/` not named at all (sheet.md section 1) | "One file's syntax tree." The writer and the place of an offset are named as what it covers (sheet.md:17-22) | PASS |
| H2 each lever changes inside the crate | PASS: the one-pass writer (row 33's tree half) and the probes (row 22's tree half) are private to FileTree and FileTreeWriter | none | PASS |
| I1 no open choice; DONE WHEN starts with a command | FAIL: brief.md:52 "price-root-split.py by crate ..." (review-prechecks.md) | the five per-crate splits are written as one `for p in ...; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 .../price-root-split.py $GATE_TAG ...` line with its expected result (brief.md:66) | PASS (check-workorders: nothing for tree) |
| I2 moves cover every file | FAIL: coverage.py was clean on the tip's files, but concept `locate/` had no row for src/locate.rs or src/locate/interface.rs. The lib.rs row said "mod tree_read; mod tree_write; the 35". The Cargo.toml row lacked memchr. The brief's counts were stale (82 rows; it said ElementSets was left behind, though decision 6 carries it, row 16) | the two rows added; lib.rs, Cargo.toml and the counts fixed (103 rows); the brief names ElementSets carried and the 18 builder words left behind | PASS (coverage: no tree failure) |
| I3 tests carried; contract tests per port | FAIL: the three value_test.rs files had no test in tests.tsv (an empty file, or a test the builder invents), and the allocation test sat where it cannot hold (F3) | tests.tsv: `a_second_file_leaves_nothing_of_the_first` [promise 4], `kinds_present_holds_each_written_kind_only`, `finished_answers_the_tree_it_wrote`; row 14 moved to the test binary; locate's row tagged [promise 6]. 21 rows: 11 carried, 5 restated, 5 new. No port, so no adapter contract test | PASS (tests-coverage: 0) |
| I4 DONE WHEN commands run as written | FAIL: `cargo tree ... lists idiomatic-sh-ryo-table only` would fail on memchr, which the work order itself adds | expected result "lists idiomatic-sh-ryo-table and memchr only" (brief.md:63). The test-name grep line finds the restated allocation trial because it keeps main's name (moves.tsv row 43) | PASS |
| I5 the contracts compile together | PASS (stub-compile.md: 0 errors, 0 warnings) | the reconcile re-runs it with the 4 added lines | PASS (by last result) |
| J1 quotes match | PASS (check-quotes: 0) | one quote added (`ordinal_of`, service.rs:1045), checked | PASS |
| J2 ledger fates | PASS (check-ledger: 305 declarations, 0 failures) | none | PASS |
| J3 summary matches the listing | FAIL: the summary had no word of `locate/` (Locate, LocateService, Place). It said "3 items private", PORTS `NodeColumn`, "api.txt (234 lines)", a dependency on table only, and `kind_codes` with "one caller" | `locate/` added to What it does, USE CASES and FACTORIES; promise 6 (one place for an offset); counts, dependencies and callers fixed | PASS |
| K1 nodes and edges match | PASS: dataflow.dot has Locate, TreeRead, TreeWrite and FileTree, FileTreeWriter, LocateService with their `implements` edges | none (re-generated in scratch: the same edges with LocateService under FACTORIES) | PASS |
| K2 dataflow.py passes | PASS (no tree failure) | none | PASS |
| K3 the probe type-checks | PASS (stub-compile.md section 1: 0/0) | none | PASS (by last result) |
| L1 no language concept | PASS (leaks: 0 for tree; language names appear only in prose provenance, which leaks.py reads as record) | none | PASS |
| L2 no rule or linter concept | PASS (leaks: 0) | none | PASS |
| L3 relations and kinds come from languages | PASS: the tree holds kind and field codes (`KindBits`, `FieldCode`) the language writes, and names no kind | none | PASS |
| L4 no benchmark pack read | PASS (leaks, check-graph: 0) | none | PASS |

Fails before: A3, A4, A5, A6, D4, E4, F3, H1, I1, I2, I3, I4, J3 (13). Fails after: none in this crate's sheets. E4's
rule line, E2's description and the cross-crate notes below wait for the reconcile.

## Needs other crates (for the reconcile pass; not edited here)

1. **tm-entries.md.** In 6a, `test-only-features` adds `"idiomatic-sh-ryo-tree/fixtures"` to `features` (E4). The
   `domain-tree` description (line 32) and domain-interfaces.md section 2 say "two concepts". There are three: add
   `locate/`.
2. **domain-interfaces.md section 2.** `TreeRead` gains `ordinal_of(&self, Position) -> ChildOrdinal` (23 reads). The
   `file_tree/value.rs` line drops `ordinal_of`, keeping `kind_codes`. Add the `locate/` concept tree (interface,
   service, service_test, types).
3. **application/execute, application/project.** Each holds a `LocateService` of its own (dataflow.md D14, accepted 29
   Nov: "this crate CALLS, privately"). `LocateService` is now under the tree's FACTORIES. If C6/A6 are read strictly,
   each takes `L: Locate` at `new` and the edges' compositions pass `LocateService::default()` (checks/dataflow_paths.py
   COMPOSITIONS). The tree is unchanged either way.
4. **domain/operators.** Select reads `NodeColumn::Ordinal` and sorts views by ordinal with `TreeRead::ordinal_of`.
   Those were the tip's finish.rs:930 and view_choice.rs:84, which operators moves.tsv row 597 sends to "the tree's
   readers". The listing needs no change; the sheet could name the read.
5. **Stub compile and probe.** Re-run for the 4 added public lines (`TreeRead::ordinal_of`, `FileTree::ordinal_of`,
   `FileTree::kind_codes`, `FileTreeWriter::classify_written_fields`) and the 7 moved between sections.
6. **Gate map.** moves.tsv changed: re-run checks/crate-map-from-moves.py before the per-crate split. The map records a
   digest of the work orders and refuses a stale one.

## Owner questions

None. Every fix restores the build-139 shape (a tip call made public again, a test placed where it can hold, an ignore
the tip already carries) or corrects a count or a section.
