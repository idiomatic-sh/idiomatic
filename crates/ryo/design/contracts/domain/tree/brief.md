# Build domain/tree

BEAD: ryo-fmx3.1.13.23.5.5            WORKTREE: /workspaces/ryo-build/tree
BRANCH: claude/ryo-tree-tree            PR BASE: claude/ryo-tree-symbols
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-tree      (package idiomatic-sh-ryo-tree, library ryo_tree)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.5 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.6 | the spec this build follows (spec.md section 0) | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | - |

## 1. Inputs

C = `$SHEETS` = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. Your files: C/domain/tree/{api.txt,
   moves.tsv,
tests.tsv, sheet.md}. Paths in moves.tsv are in /workspaces/idiomatic-public-benchmark at the named revision, read with
`git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`.

What you build: One file's syntax tree. The crate owns build 139's node table, renamed: `FileTree` (the tree, read
   through `TreeRead` and its supertrait `TreeText`) and `FileTreeWriter` (written in one pass through `TreeWrite`),
   plus `Locate`, which turns a byte offset into a line and character column. A language's walk writes the tree; the
   screen, operators, execute, relations and the language read it, through concrete values or generic helpers,
   never `dyn`. `FileTree` and `FileTreeWriter` are values made by `FileTree::default` and `writer`; the writer
   takes the language vocabulary width.
   `LocateService<I>` is the one service: it is handed the `I: Instruments` adapter through `new` and is composed by
   execute (`ScanEnv::Locate`) and project's cross-file run.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes |
| tests.tsv | every test that must pass |
| sheet.md | the evidence: build 139 and main quotes, the Files list (section 5t) |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

- Your dependencies are the generated stubs (BUILD.md section 3 step 3). Ryo crates you import: idiomatic-sh-ryo-table
  (`Position`, `Offset`, `ByteSpan`, `Count`, `NameText`, `NO_SPAN`, `ColumnIndex`, `IndexKey`, `IndexSpare`,
  `RowCount`,
  `RowNumber`, `MatchedRows` only), idiomatic-sh-ryo-measure (`LocateService<I>`'s kit). Outside: memchr =2.8.3 (build
  139's workspace version). Dev: dhat =0.3.3 (the allocation tests, build 139's counter), divan =0.1.21
  (build 139's lock). Each allocation test is the one `#[test]` of its own binary, so one dhat profiler runs a process.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | Compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features`; clippy `-D warnings` | Builder (item 9 BUILDER) |
| S2 | Public interface equals api.txt | prints nothing | `cargo public-api` + `checks/listing-diff.py` | Builder (item 9 BUILDER) |
| S3 | Every tests.tsv test passes | all test rows pass, none ignored | nextest and doctests | Builder (stub-free), Integrator (all) (item 9) |
| S4 | No file over 400 lines, no ignore | prints nothing | `find .. awk`, `git grep 'tastemaker: ignore'` | Builder (item 9 BUILDER) |
| S5 | Checklist A-N all PASS | every line PASS or n/a with its reason | section 4 | Builder + Integrator (before done) |
| S6 | Findings identical to build 139 | identical (BUILD.md section 3 step 4) | 12 workloads of `build/ports/short-check.sh` | Integrator (from the first layer that builds an image) |
| S7 | G1 instructions: `ryo_tree` and the program total | no crate of at least 1% of build 139's total, and no total, more than **+0.2%** against build 139, on fastapi, dagster, hono, ripgrep, root; each run's `CRATE ryo_tree` line within +0.2% or `below floor` (gate-nocopy.md:13) | Callgrind exclusive Ir by crate, median of 3 passes | Integrator (item 9 INTEGRATOR) |
| S8 | G3 allocator calls | no workload more than build 139's count **+0.5%** (gate-nocopy.md:15; gate-outcome.md:62) | Callgrind allocator calls per bench | Integrator (item 9 INTEGRATOR) |
| S9 | Bar cell: total CPU, one worker | `median(new) <= median(b139) x (1 + NF)`: dagster nf139 18.167 CPU-s NF 0.75%; fastapi 1.990 NF 1.67%; Django 8.195 NF 1.30%; pandas 10.260 NF 1.85% (gate-outcome.md, each project's "total CPU, one worker" cell) | gate-window.py / gate-compare.py | Integrator (bead .27) (gate) |
| S10 | Bar cell: peak, one worker (G2) | at build 139 or better beyond noise: fastapi 240.0 MiB, dagster 419.3, Django 386.1, pandas 361.3, NF 0.00% (gate-outcome.md, each project's "peak, one worker" cell) | heap observer high water | Integrator (bead .27) (gate) |
| S11 | Bar-cell rule (every cell) | no cell worse than build 139 beyond that cell's measured noise floor, build 139 re-measured in the same window, medians of three passes, NF from nf139 (gate-outcome.md:40-56); an expected improvement that does not show is OWED (:57-60) | gate-outcome.md table | Integrator (bead .27) (gate) |
| S12 | Row 33 held (the writer's one pass) | first half django 1.826 -> 0.703, dagster 3.878 -> 1.560 stays won: `TreeWrite`'s calls unchanged (perf-gains.tsv row 33; sheet.md section 7) | the gate's CPU cells | Integrator (gate) |
| S13 | Row 22 held (tree half) | the start, end and parent probes built on the first ask, once per file (perf-gains.tsv row 22's whole change: set-ups 557,238 -> 24,973, -5.645 CPU-s; the tree half has no figure of its own) | the gate's CPU cells | Integrator (gate) |
| S14 | Per-step seams | - | n/a: reset per file and fill on first in-range request, none per step, so no landing-gate line | - |
| S15 | Expected improvements | fastapi ≤1,455,145,815 pair-screen Ir and ≤350,349 File::pass calls | joint screen gate, upgrades.md §1.4, Python CPU1 and wall10 better beyond NF | Integrator; any missed target is OWED |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml: package idiomatic-sh-ryo-tree, lib ryo_tree. `[dependencies]`: idiomatic-sh-ryo-table,
      idiomatic-sh-ryo-measure,
   memchr =2.8.3. `[dev-dependencies]`: dhat =0.3.3, divan =0.1.21.
   The manifest declares no Cargo features. The four test binaries use ordinary Cargo discovery.
   Set `[[bench]] name = "performance", harness = false`.
   Use an isolated workspace root with the pinned workspace lint tables and lock. Set [lints] workspace = true.
   The tree to create (sheet.md 5t; every file under 400 lines, no ignore):

   ```text
   idiomatic-sh-ryo-tree/                 # the crate folder
   ├── Cargo.toml                         # the manifest: production and dev dependencies
   ├── README.md                          # the sheet's Owns sentence
   ├── LICENSE                            # from language (path-only)
   ├── benches/                           # the crate's bench
   │   └── performance.rs                 # divan: every TreeRead, TreeWrite and Locate method at N and 4N (item 6 BENCH)
   ├── tests/                             # the integration test targets
   │   ├── writer-reference.tsv           # two measured allocator ceilings from the pinned reference driver
   │   ├── constant_allocations.rs        # one dhat process for the fixed-depth test
   │   ├── allocations.rs                 # dhat::Alloc as the global allocator; writer growth test, alone
   │   ├── crossings.rs                   # dhat::Alloc as the global allocator; tree_reads_cross_no_owned_cell, alone
   │   └── points.rs                      # tree_enters_every_point
   └── src/                               # the crate's code
       ├── lib.rs                         # mod lines and the flat `pub use` of the listing's names
       ├── cases.rs                       # the case harness, cfg(test): Case, CaseName, Expect, Word, run
       ├── tree_read.rs                   # mod lines for `tree_read/`
       ├── tree_read/                     # reading the tree
       │   ├── interface.rs               # pub trait TreeRead: TreeText (19 reads), each read's doc example on it
       │   ├── service.rs                 # impl TreeRead for FileTree
       │   ├── service_test.rs            # the tip's 10 case rows; the probe tests
       │   ├── types.rs                   # the tree words (sheet.md 5t list), ElementSets public
       │   ├── constants.rs               # IMPLIED, KIND_LIMIT, NO_FIELD, TOKEN (+ PRESENCE_BITS, PENDING, UNSPECIFIED_CODE pub(crate))
       │   ├── file_tree.rs               # mod lines for `file_tree/`
       │   ├── file_tree/                 # the tree value
       │   │   ├── value.rs               # FileTree: derives Default; writer, structured_writer, kind_codes; its lazies; id_after, index
       │   │   └── value_test.rs          # a_second_file_leaves_nothing_of_the_first
       │   ├── kinds_present.rs           # mod lines for `kinds_present/`
       │   └── kinds_present/             # the kinds a tree holds, a value
       │       ├── value.rs               # KindsPresent: kinds, presence_of, intersects and clause collection
       │       └── value_test.rs          # kinds_present_holds_each_written_kind_only
       ├── tree_text.rs                   # mod lines for `tree_text/`
       ├── tree_text/                     # the tree's texts and file-level facts
       │   ├── interface.rs               # pub trait TreeText (6 reads)
       │   └── service.rs                 # impl TreeText for FileTree; private text_of, clear, record, listed, count
       ├── numbering.rs                   # mod lines for `numbering/`
       ├── numbering/                     # the writer's numbering helpers, crate-private
       │   ├── interface.rs               # pub(crate) trait Numbering
       │   └── service.rs                 # NumberingService
       ├── locate.rs                      # mod lines for `locate/`
       ├── locate/                        # placing an offset as line and column
       │   ├── interface.rs               # pub trait Locate { place_of, next_file }
       │   ├── service.rs                 # LocateService<I>; its two points
       │   ├── service_test.rs            # finding_columns_count_characters_and_accept_an_eof_span
       │   └── types.rs                   # Place, Line, LineColumn, PlaceBytes, TreePoint
       ├── tree_write.rs                  # mod lines for `tree_write/`
       └── tree_write/                    # writing the tree in one pass
           ├── interface.rs               # pub trait TreeWrite (12 writes), each write's doc example on it
           ├── service.rs                 # impl TreeWrite for FileTreeWriter<'_>, over NumberingService
           ├── service_test.rs            # form_of_answers_as_is_token_did; a_recorded_walk_replays_its_calls; unlocated
           ├── file_tree_writer.rs        # mod lines for `file_tree_writer/`
           └── file_tree_writer/          # the writer value
               ├── value.rs               # FileTreeWriter: finished, classify_written_fields
               └── value_test.rs          # finished_answers_the_tree_it_wrote
   ```

2. MOVE THE CODE (moves.tsv, 119 rows)
   Count per kind: rewritten 40, signature 38, path-only 17, left-behind 24 (sum 119).
   L = 2a207464c:crates/ryo/crates/language/src/domain; T = crates/ryo/crates/domain/idiomatic-sh-ryo-tree.

   The file and each embedded segment number opening nodes first and pending tokens next. Keep each embedded root,
   first-token boundary and exclusive end; node_count counts file-segment nodes only.

   Prefer explicit decoded bytes, otherwise copy the available embedded logical byte range, including WholeHost;
   without either, return AsWritten.

   Implement pub(crate) clear and refill on KindsPresent over the existing kind buckets and vocabulary width. Keep
   PresenceWord private. Only the concept test uses #[cfg(test)] pub(super) word_count.

   Use ryo_table::ByteSpan for PendingToken decoded ranges, pend, logical_text and decoded_token. Drop Debug from
   BuilderState and its private writer wrapper.

   Discard provisional start/end and child/root indexes after every classifier callback, before restoring fields,
   and on each writer mutation. Recycle ColumnIndex buffers. Finished reads initialize each requested index once.

   Use ByteSpan { start: Offset::from(0), end: Offset::from(0) } in mapped, span_of and the implied-node example.
   Absent subtree_end_of returns Position::from(u32::from(id).saturating_add(1)).

   ElementSets::default() sets both masks empty, parent kind zero and root Child. The size and alignment
   assertions each require 64 bytes.

   Generic traversal tests inspect the local CallLog. Complete walks use FileTreeWriter for classification
   and finished().

   Screen calls intersects on the borrowed bitmap once per distinct prepared clause before pair checks.
   Under upgrades.md §1 the fastapi one-worker pair-
   screen target 1,455,145,815 Ir and 350,349 File::pass calls; Python one-worker CPU and ten-worker wall improve
   beyond noise, with identical findings and replay receipts.

   | Concept | Source (rev:path:lines) | Destination | Kind | What changes |
   |---|---|---|---|---|
   | tree_read | L/node_table/types.rs:13-31 | T/src/tree_read/file_tree/value.rs | signature | `NodeTable` renamed `FileTree`; its compile_fail,E0603 doctest kept |
   | tree_read | L/node_table/types.rs:33-85 | T/src/tree_read/file_tree/value.rs | signature | private layout of `FileTree`: the kind column `Vec<KindBits>` (no cast; `unsafe_code` is forbid), `texts` a private `Vec<u8>`, and the lazies `by_start`, `by_end` (`OnceLock<ColumnIndex>`), `attached`, `roots` (`OnceLock<Vec<..>>`), `spare` (`Mutex<IndexSpare>`) |
   | tree_read | L/node_table/types.rs:124-156; L/diagnostics/types.rs:6-27; L/elements/types.rs:360-371 | T/src/tree_read/file_tree/value.rs | path-only (3 rows) | private layout of `FileTree` (the diagnostics' text buffer a private `Vec<u8>`) |
   | tree_read | L/node_table/types.rs:1-11 | T/src/tree_read/types.rs | rewritten | imports: table words from ryo_table, tree words local |
   | tree_read | L/node_table/types.rs:87-97, 176-197, 199-209, 235-267, 371-391 | T/src/tree_read/types.rs | signature for KindSet and FieldCode; other rows path-only | `KindSet(pub [MaskWord; 4])`, `Implied`, `opaque FieldCode`, `EmbeddedRoot`, `EmbeddedText`, `EmbeddedSpan`; each with the derives api.txt tags (build 139's) |
   | tree_read | L/node_table/types.rs:99-122 | T/src/tree_read/types.rs | signature | `ElementSets`, public (decisions 6, 7), `#[repr(C, align(64))]`: `child_kinds: KindSet`, `child_fields: FieldSet` (new beside it), `parent_kind: KindBits`, `root: Rootedness { Child, Root }` |
   | tree_read | L/node_table/types.rs:211-233 | T/src/tree_read/kinds_present/value.rs | signature | `KindsPresent` a value, field private; `PresenceWord` private |
   | tree_read | L/node_table/constants.rs | T/src/tree_read/constants.rs | rewritten | private usize width 64 without a cast; keep PENDING |
   | tree_read | L/diagnostics/types.rs:29-65; L/elements/types.rs:95-108 | T/src/tree_read/types.rs | signature for DiagnosticCode; SyntaxAcceptance path-only | `DiagnosticCode`, `DiagnosticPhase`, `TreeImpact`, `DiagnosticMetadata`; `SyntaxAcceptance` |
   | tree_read | L/diagnostics/types.rs:67-82 | T/src/tree_read/types.rs | signature | `Diagnostic<'a> { start, end, message: NameText<'a>, metadata: DiagnosticMetadata }` |
   | tree_read | 2a207464c:relations/src/domain/relations/types.rs:19-21, 41-47, 375-378, 429-452; relations/src/domain/elements/types.rs:5-62; relations/src/domain/terms/types.rs:78-80 | T/src/tree_read/types.rs | signature for opaque scalars; NodeColumn path-only | `Extent`; `KindBits`, `Flags`; `PropertyId`; `NodeColumn`; `ExpansionId`, `ElementOrigin`, `EmbeddedMapping`, `EmbeddedSource`, `Expanded`; `ChildOrdinal` |
   | tree_read | relations constants.rs:108-109, 186-187 | T/src/tree_read/constants.rs | path-only (2 rows) | `TOKEN`, `IMPLIED` |
   | tree_read | relations constants.rs:177-178; relations service.rs:238-239 | T/src/tree_read/constants.rs | signature (2 rows) | `NO_FIELD: FieldCode` (was `FieldId`); `KIND_LIMIT: Count` (was usize) |
   | tree_read | L/node_table/service.rs:1-22 | T/src/tree_read/service.rs | rewritten | imports: the cell words, `NO_SPAN`, `ColumnIndex`, `IndexKey`, `IndexSpare` from ryo_table (no ignore line) |
   | tree_read | L/node_table/service.rs:23-26 | T/src/tree_read/file_tree/value.rs | path-only | `id_after`, `pub(crate)` (the writer and the reads call it); beside it `pub(crate) fn index(Position) -> usize` (`usize::try_from(u32::from(p))`), called wherever the tip wrote `usize::from(Position)` |
   | tree_read | L/node_table/service.rs:28-93, 95-110 | T/src/tree_read/file_tree/value.rs | signature (2 rows) | `builder` -> `FileTree::writer(&mut self, Count) -> FileTreeWriter`; `structured` -> `FileTree::structured_writer(&mut self, Count, &[KindSet])` |
   | tree_read | L/node_table/service.rs:929-1023, 1025-1052, 1054-1165, 1269-1329, 1392-1418, 1455-1487, 1489-1526 | T/src/tree_read/service.rs | signature (7 rows) | `impl TreeRead for FileTree`: `kind_of`, `parent_of`, `span_of`, `field_of`, `ordinal_of`, `subtree_end_of`, `children_of`, `ids_of_kind`, `ids_of_field`, `kinds_present`, `node_count`, `element_count`, `implied_of`, `own_end`; `is_token` -> `form_of -> ElementForm { Node, Token }`; `table: &NodeTable` becomes `&self`; bodies only |
   | tree_read | L/node_table/service.rs:929-1329 | T/src/tree_read/interface.rs | rewritten | each read's doc comment and example on its `TreeRead` declaration |
   | tree_read | L/node_table/service.rs:1167-1185, 1187-1227 | T/src/tree_read/file_tree/value.rs | signature (2 rows) | `FileTree::kind_codes -> &[KindBits]` (was `&[u16]`), public inherent; `field_codes`, `parent_ids` private |
   | tree_read | L/node_table/service.rs:1229-1267 | T/src/tree_read/file_tree/value.rs | signature | `starts`, `ends` private: each element's own offsets are `span_of`; the probes read them for their keys |
   | tree_read | 2a207464c:executor/src/finish.rs:1059-1068 | T/src/tree_read/file_tree/value.rs | rewritten | the start and end probes `starting_at`/`ending_at` read: each a `ryo_table::ColumnIndex` built on the first ask by `ryo_table::row_lookup::service::build` (as finish.rs:1063), held in a `OnceLock`, its buffers from and back to the `Mutex<IndexSpare>`, taken back by `writer` (decision 11); `starting_at`/`ending_at` answer `impl Iterator<Item = Position>` over the index's rows (decision 12); the line probe stays with execute |
   | tree_read | 2a207464c:executor/src/finish/file_version.rs:71-93 | T/src/tree_read/file_tree/value.rs | rewritten | what `child_rows` and `attached_roots` read: the attached roots per host and the nonzero self-parented positions in order with their fields (`extra_roots` as `AttachedRoot`), each in a `OnceLock` cleared by `writer` |
   | tree_read | L/node_table/service_test.rs | T/src/tree_read/service_test.rs | signature | the case table over `FileTree`/`FileTreeWriter`; Assert kinds 3 and 329 via kinds()/presence_of(); assert six words only in kinds_present/value_test.rs. |
   | tree_read | 2a207464c:executor/src/finish/file_version.rs:126-149 | T/src/tree_read/service_test.rs | rewritten | `parent_probe_includes_each_attached_root_and_concrete_child` over `FileTree` with `child_rows` |
   | crate | new (restating 2a207464c:language/src/cases.rs:1-19, 41-141) | T/src/cases.rs | rewritten | E belongs only on the runner Result. The discovered succeeds test calls run(CASES, Word::Succeeds, subject). Keep only what the ten rows construct (`Word::Succeeds`, `Expect::Value`) |
   | tree_read | new | T/src/tree_read/types.rs | rewritten | `ElementForm`, `TokenText<'a> { Decoded(NameText<'a>), AsWritten }`, `PropertyText<'a> { Recorded(NameText<'a>), Unrecorded }` |
   | tree_read | new | T/src/tree_read/interface.rs | rewritten | `pub trait TreeRead: TreeText`, no default bodies |
   | tree_read | new | T/src/tree_read.rs, T/src/tree_read/file_tree.rs, T/src/tree_read/kinds_present.rs | rewritten (3 rows) | module files |
   | tree_read | new | T/src/tree_read/kinds_present/value_test.rs, T/src/tree_read/file_tree/value_test.rs | rewritten (2 rows) | `kinds_present_holds_each_written_kind_only`; `a_second_file_leaves_nothing_of_the_first` |
   | tree_text | L/node_table/service.rs:1331-1342 | T/src/tree_text/service.rs | rewritten | Borrow the private text Vec directly. Convert both Offset endpoints via u32::from and usize::try_from, use checked range and UTF-8 reads with the empty fallback, and return NameText::from. |
   | tree_text | L/node_table/service.rs:1344-1390, 1420-1453, 1528-1556 | T/src/tree_text/service.rs | signature (3 rows) | `decoded_of -> TokenText`, `property_of -> PropertyText` (no Option); `acceptance_of`, `syntax_error_count`; `embedded_segments` |
   | tree_text | L/facts/service.rs:287-316 | T/src/tree_text/service.rs | rewritten | `diagnostics` reads the tree's diagnostics column as `syntax_error_rows` does; `syntax_error_rows` stays in outbound/language |
   | tree_text | L/diagnostics/service.rs:14-80, 113-117 | T/src/tree_text/service.rs | path-only | `clear`, `record`, `listed`, `count`, `pub(crate)`; `record` takes `NameText` in place of `ReportText`; `listed` answers `Diagnostic<'_>` (message a `NameText` of the private text buffer) |
   | tree_read | L/diagnostics/constants.rs:5-6 | T/src/tree_read/constants.rs | path-only | `UNSPECIFIED_CODE`, `pub(crate)` |
   | tree_text | new | T/src/tree_text/interface.rs, T/src/tree_text.rs | rewritten (2 rows) | `pub trait TreeText` (6 reads), no default bodies; module file |
   | numbering | L/node_table/service.rs:112-276 | T/src/numbering/service.rs | rewritten | the writer's private helpers `in_set`, `structure_of`, `mapped`, `numbered`, `listed`, `presence`, `placed` |
   | numbering | new | T/src/numbering/interface.rs, T/src/numbering.rs | rewritten (2 rows) | `pub(crate) trait Numbering`; module file |
   | tree_write | L/node_table/service.rs:278-844 | T/src/tree_write/service.rs | signature | `impl TreeWrite for FileTreeWriter`: `enter_node`, `enter_implied_node`, `enter_unlocated_node`, `leave_node`, `token`, `decoded_token`, `node_property`, ..; `enter_unlocated_node` spans `ryo_table::NO_SPAN`; `diagnose` calls the private `record` with `NameText` |
   | tree_write | L/node_table/service.rs:278-844 | T/src/tree_write/interface.rs | rewritten | each writer function's doc comment and example on its `TreeWrite` declaration |
   | tree_write | L/node_table/types.rs:269-287 | T/src/tree_write/file_tree_writer/value.rs | signature | `NodeTableBuilder` renamed `FileTreeWriter` |
   | tree_write | L/node_table/types.rs:289-369; L/elements/types.rs:81-88; L/node_table/service.rs:1558-1578 | T/src/tree_write/file_tree_writer/value.rs | signature for builder state; private helpers follow moves.tsv | writer state |
   | tree_write | L/node_table/service.rs:846-874, 876-927 | T/src/tree_write/file_tree_writer/value.rs | signature (2 rows) | `finished(&mut self) -> &FileTree`; `classify_written_fields` public inherent (go's walk calls it) |
   | tree_write | new | T/src/tree_write/interface.rs, service_test.rs, file_tree_writer/value_test.rs, T/src/tree_write.rs, T/src/tree_write/file_tree_writer.rs | rewritten (5 rows) | `pub trait TreeWrite` (12 writes); the local CallLog; `form_of` as `is_token`; `finished_answers_the_tree_it_wrote`; module files |
   | locate | 2a207464c:core/src/inbound/use_cases/lint/coordinates.rs:1-31 | T/src/locate/service.rs | signature | `FindingCoordinates::at` becomes `impl Locate for LocateService<I>` (`place_of`: fill the line starts on a file's first in-range call) |
   | locate | coordinates.rs:33-46 | T/src/locate/service_test.rs | path-only | `finding_columns_count_characters_and_accept_an_eof_span`, its `None` row read as `Place::Missing` |
   | locate | 2a207464c:core/src/domain/finish/service.rs:24-58 | T/src/locate/service.rs | rewritten | Borrow the slice from PlaceBytes and convert Offset through u32::from. Preserve the LF scan, byte clamp, lossy UTF-8 character count, EOF placement and one-based saturating Line and LineColumn conversions in Place::At. |
   | locate | 2a207464c:core/src/domain/finish/types.rs:1-26 | T/src/locate/types.rs | signature | `FileLine`, `ColumnNumber`, `Point` are the public `Line`, `LineColumn`, `Place`; `LineStarts` private |
   | locate | new | T/src/locate.rs, T/src/locate/interface.rs | rewritten (2 rows) | module file; `pub trait Locate { place_of, next_file }` |
   | crate | new | T/tests/allocations.rs | rewritten | writer_growth_on_reused_columns. Use N=256 and 4N=1024 elements, a vocabulary of two kinds, one root of kind 0 with all remaining elements one-byte tokens of kind 1, field 0 throughout and no properties. Warm each implementation at 4N so all column and bucket capacities suffice. With dhat total_blocks deltas around the same write and seven ordinary reads, require at each size no more allocations than build 139 using both pinned reference counts. |
   | crate | new | T/tests/crossings.rs | rewritten | `tree_reads_cross_no_owned_cell`, its own binary with the same dhat allocator and testing profiler |
   | crate | new | T/tests/points.rs | rewritten | `tree_enters_every_point` |
   | crate | new | T/benches/performance.rs | rewritten | the divan bench of BENCH (item 6), through the public constructors only |
   | crate | new | T/src/lib.rs, T/Cargo.toml, T/README.md | rewritten (3 rows) | mod lines and flat `pub use`; manifest as item 1; the Owns sentence |
   | crate | 2a207464c:language/LICENSE | T/LICENSE | path-only | the crate licence |

   LEFT BEHIND (24 rows):
   - L/node_table/types.rs:158-174: a second `ByteSpan` (ryo_table's `ByteSpan` is the one).
   - 2a207464c:relations/src/domain/relations/types.rs:370-373 `FieldId` (`FieldCode` is the one).
   - L/node_table.rs (module file; the language leaves whole).
   - 2a207464c:core/src/domain/finish.rs (module file; `locate.rs` replaces it), finish/constants.rs and
     finish/errors.rs (comments only).
   - L/elements/types.rs: the 18 element-table builder words (`Numbers` :18-24, `WrittenColumn` :33-41, `KindSum`
     :90-93,
     `NodeAccess` :110-117, `NativeColumns` :119-126, `NativeReader` :128-133, `Elements` :135-160, `TableState`
        :162-168,
     `ElementsEngine` :170-215, `LanguageScratch` :231-233, `TableBuilder` :242-249 (defined anew by outbound/language),
     `BuilderEngine` :268-287, `Completion` :303-310, `CompletionEngine` :312-323, `Tree` :339-349 (a borrowed view
     of an
        element table with its bytes and file id; `FileTree` and the caller's bytes take its place),
     `TableWriting` :351-358, `SourceOrder` :373-381, `CompletionRequirement` :383-391): the tree is built by
        `FileTreeWriter`'s one pass.

3. MATCH THE PUBLIC INTERFACE (api.txt)
   USE CASES: `TreeRead` (19 reads) with its supertrait `TreeText` (6 reads), `TreeWrite` (12 writes),
      `Locate`
   (`place_of`, `next_file`); the values `FileTree` (`Default`, `writer`, `structured_writer`, `kind_codes`),
      `FileTreeWriter`
   (`finished`, `classify_written_fields`), `KindsPresent` (`kinds`, `presence_of`, `intersects`);
   the words (`KindSet`, `FieldSet`,
   `ElementSets`, `AttachedRoot`, `Presence`, `Rootedness`, `NodeColumn`, `ElementForm`,
      `TokenText`,
   `PropertyText`, `Diagnostic*`, `Embedded*`, `Place`, `Line`, `LineColumn`, `PlaceBytes`), constants and root exports.
   Locate keeps TreePoint and its PointName conversion private.
   PORTS (0 local declarations): LocateService receives the imported Instruments contract.
   FACTORIES (4 lines): `LocateService<I>`, `impl<I: Instruments> Locate for LocateService<I>`, `LocateService::new(I)`,
      its re-export.
   Must NOT be public: `field_codes`, `parent_ids`, `starts`, `ends`, `classify_fields`; the diagnostics' `clear`,
   `record`, `listed`, `count` and `UNSPECIFIED_CODE`; `id_after`, `index`; `PresenceWord`; `LineStarts`;
   `LocateService`'s `Default` (replaced by `new(I)`); no raw `&[u16]`/`&[u32]` column
      (only
   `kind_codes -> &[KindBits]`); node_property_fmt returns std::fmt::Result.

4. WIRE ITS DEPENDENCIES (no flags)
   a) Constructors and factories:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `LocateService::new(I)` | the `I: ryo_measure::Instruments` adapter, generic (default compositions pass `InstrumentsOff`) | execute (`ScanEnv::Locate`) and project's cross-file run, composed at the edges; the bench passes `ryo_measure::instruments::service::off()`; `tree_enters_every_point` passes `PointLog::default()` |
   | `FileTree::default()` (value) | nothing | once per worker by the language's walk, execute, project |
   | `FileTree::writer(&mut self, Count)`, `structured_writer(&mut self, Count, &[KindSet])` (value) | the language kind count; only structured_writer also takes enclosing kind sets | once per file by the language's walk |
   | local CallLog (service_test.rs) | nothing | tests only |

   Every `TreeRead`/`TreeWrite` caller is generic (`impl TreeRead`, `ryo_screen::ScreenFile::Tree: TreeRead`, operators'
   `PlanInputs::Tree`) or names `FileTree`; never `dyn`.
   b) This crate must NEVER build or reach for: a store, a scheduler, a clock, a tool or a kit (the adapter is handed
      in), a
      global or static, another crate's service. A reused FileTree keeps its columns across resets.
      The buckets, texts and element columns may grow when their capacity is exceeded.
   c) NO CONFIG FLAGS: no Cargo features; no environment read; no mode or boolean
      argument (`is_token
      -> bool` became `form_of -> ElementForm`); no cfg switch except `cfg(test)` on private test modules.
      Generic readers take a TreeRead implementation.
      Locate is injected as a service.
   d) Measuring: two points, both in `LocateService`, each at most once per file: `tree.locate.next_file`
      (`TreePoint::NextFile`) and
      `tree.locate.line_starts` (`TreePoint::LineStarts`, the line-start fill on a file's first in-range
      `place_of`). `FileTree`
         and
      `FileTreeWriter` take no instruments: every `TreeRead` and `TreeWrite` call is per element and `place_of` is per
         finding
      row; the calls made once per file or worker (`default`, `writer`, `finished`, `classify_written_fields`) are
         measured at the
      calling service's point. Deliberately no point at the places under NOT MEASURED AT A POINT below; they are
         measured out of
      process by crate. Item 6 PROFILE is the form checks/profiling.py reads.

5. WRITE THE TESTS (tests.tsv, 36 rows)
   carried 11, restated 4, new 16.

   | Proves | Tests | File |
   |---|---|---|
   | the tip's case rows, carried (10) | `nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order`, `a_node_subtree_ends_after_its_last_descendant_node`, `children_merge_nodes_and_tokens_in_source_order`, `kinds_past_the_fourth_word_are_present`, `a_decoded_text_stays_with_its_token_once_tokens_are_numbered`, `an_embedded_segment_follows_the_tokens_under_its_host`, `a_table_with_no_embedded_segment_ends_its_own_tree_at_its_last_element`, `the_own_tree_ends_where_the_first_embedded_segment_starts`, `the_readers_answer_ordinal_kind_ids_property_acceptance_and_errors`, `an_implied_node_says_so_and_no_other_id_does` | src/tree_read/service_test.rs |
   | the engine is out of reach (carried) | `NodeTable compile_fail,E0603 doctest` | src/tree_read/file_tree/value.rs |
   | the tree's indexes (restated, new) | `parent_probe_includes_each_attached_root_and_concrete_child` over `child_rows`; `start_and_end_probes_answer_each_element_at_its_offset` | src/tree_read/service_test.rs |
   | implementation tests | exercise FileTree, FileTreeWriter and LocateService directly as specified in tests.tsv | private service_test.rs modules |
   | fixed-depth files | constant_file_allocations, exact equality at N and 4N | tests/constant_allocations.rs |
   | writer growth (new) | `writer_growth_on_reused_columns`: compare warmed counts at both sizes to build 139 (tests.tsv) | tests/allocations.rs |
   | the doc examples (restated) | `the doc examples of the public calls`: one example per public method or call, on the trait or value call | src/ |
   | the unlocated span (new) | `an_unlocated_node_spans_no_span` | src/tree_write/service_test.rs |
   | form instead of a bool (restated) | `form_of_answers_as_is_token_did` | src/tree_write/service_test.rs |
   | locating (restated) | `finding_columns_count_characters_and_accept_an_eof_span`: CRLF and multibyte counted, end of file placed, past the end `Place::Missing` | src/locate/service_test.rs |
   | thread safety (new) | `file_tree_and_writer_are_send_and_sync` | src/tree_read/file_tree/value.rs |
   | the fixture (new) | `a_recorded_walk_replays_its_calls` | src/tree_write/service_test.rs |
   | the values (new) | `a_second_file_leaves_nothing_of_the_first`, `kinds_present_holds_each_written_kind_only`, `finished_answers_the_tree_it_wrote` | file_tree/value_test.rs, kinds_present/value_test.rs, file_tree_writer/value_test.rs |
   | no owned cell crosses (new) | `tree_reads_cross_no_owned_cell`: the seven ordinary reads in tests.tsv and warmed probe lookups allocate nothing | tests/crossings.rs |
   | segment form, logical bytes, missing IDs and properties | the four named service cases in tests.tsv | src/tree_read/service_test.rs |
   | provisional and unused indexes | classify/read/append/read and ordinary reads with all four caches empty | src/tree_read/file_tree/value_test.rs |
   | every point entered (new) | `tree_enters_every_point`: `LocateService::new(PointLog::default())` over two fixture files; the local log contains balanced reset and fill events in order | tests/points.rs |

6. PROFILE
   TAKES INSTRUMENTS: `LocateService::new` (`I: ryo_measure::instruments::interface::Instruments`, generic): `Locate` is
         crossed per finding row, with per-file initialization (`next_file`, the line-start fill); `FileTree`,
         `FileTreeWriter` take none (per-element
            values,
         measured at the calling service's point)
   POINTS: `tree.locate.next_file` (`NextFile`); `tree.locate.line_starts` (`LineStarts`): each at most once per
   file, in
      `LocateService`; outcomes: none
         (`place_of`'s `Place::Missing` is per row)
   NOT MEASURED AT A POINT: each place below is per element or per row; measured out of process by crate
      `TreeRead` on `FileTree` (`kind_of`, `parent_of`, `span_of`, `children_of`, `form_of`, `decoded_of`,
         `property_of`, `ordinal_of`, ..): per-element
      `TreeWrite` on `FileTreeWriter` (`enter_node`, `token`, `leave_node`, `enter_implied_node`, ..): per-element
      `starting_at` / `ending_at`, `child_rows`, `attached_roots` and the probes they read: per-row
      the probes' build, once per file (lazily inside the first keyed read): per-row
      `KindSet` (an enclosing column's kinds): per-element
      `ElementSets` (one cache line per element, written by a structured writer): per-element
      `Locate::place_of` (`FindingCoordinates::at`): per-row; the search after the fill carries no point
   SWAPPABLE PARTS: the tree (a second `TreeRead`/`TreeWrite` backend): already generic at every reader
         (`ryo_screen::ScreenFile::Tree: ryo_tree::TreeRead`, operators' `PlanInputs::Tree`); `Locate` injected as
            `LocateService<I>`
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the public constructors only (`FileTree::default`,
         `FileTree::writer` and its real `FileTreeWriter`, `LocateService::new(ryo_measure::instruments::service::off())`):
            `tree/write`, `tree/read`, one bench
         per method of `TreeRead` (`tree_read/<method>`, 25), `TreeWrite` (`tree_write/<method>`, 12) and `Locate`
         (`locate/place_of`, `locate/next_file`), each at N and 4N elements printing ns-per-element, ns-per-element-4n,
            growth-percent
   The read fixture checks the 19 direct and six inherited reads against the same two-element file as the
   local reader tests. For timed loops populate N and 4N inputs before the clock. For writes open a fresh real writer.
   Compare each performance/tree lock entry by benchmark and measure to its matching reference at each size,
   with identical operations and workers. Write benchmarks invoke each method on the populated real writer.
   Locate benchmarks reset before a valid EOF placement and measure the reset separately.
   Read benchmark names (19 direct, six inherited):
      children_of, child_rows, attached_roots, element_count, field_of, ids_of_field, ids_of_kind, kind_of,
      node_count, parent_of, span_of, subtree_end_of, ending_at, form_of, implied_of, kinds_present,
      own_end, starting_at, ordinal_of, acceptance_of, decoded_of, diagnostics, embedded_segments,
      property_of, syntax_error_count
   LANDING GATE: none (no per-step point)
   MAY IMPORT: table (idiomatic-sh-ryo-table), measure (idiomatic-sh-ryo-measure, `LocateService<I>`'s kit); outside
      memchr;
         and for tests dhat,
            divan
   DONE WHEN: I9, I10, I11, I12

7. HOLD THE PERFORMANCE

   | Perf gain it carries (row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 33: the tree writer takes nodes in one pass (first half django 1.826 -> 0.703, dagster 3.878 -> 1.560) | tree_write/service.rs, numbering/service.rs | `TreeWrite` (`enter_node`, `token`, `leave_node`), the tip's calls unchanged, implemented by `FileTreeWriter` |
   | 22 (tree half): start, end and parent probes once per file (row 22's whole change: set-ups 557,238 -> 24,973, -5.645 CPU-s; the tree half has no figure of its own) | tree_read/file_tree/value.rs, tree_read/service.rs | `starting_at`, `ending_at`, `child_rows`, `attached_roots` read the lazies kept inside `FileTree`; the index is table's `ColumnIndex` |

   Joint screen target: S15, including matched §1.4 CPU and wall cells; every missed target is OWED.

   Every call static, never `dyn`. Mechanisms it must not change: mechanisms.md M43 (build 139's node table layout
   moves unchanged) and M50, the start/end probes and attached children relocated into `FileTree` (built once per
   file on the first ask, check G3); the one-pass writer moves unchanged (spec.md section 8).
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 by crate and total | `PRICE_BY_CRATE=1 price-root-split.py $GATE_TAG` on fastapi, dagster, hono, ripgrep, root (item 9) | Integrator |
   | G3 | `price-malloc-calls.py $GATE_TAG <project>` on the same five (item 9) | Integrator |
   | bar cells, rows 22 and 33 | gate-window.py and gate-compare.py (gate-outcome.md:76-79) | Integrator (bead .27) |
   | allocations per file and per read | `cargo nextest run` (tests/allocations.rs, tests/crossings.rs) | Builder (stub-free), Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | `benches/performance.rs` (divan; Asymptote `performance/tree`) | every `TreeRead`, `TreeWrite` and `Locate` method flat from N to 4N | `cargo bench -p idiomatic-sh-ryo-tree --bench performance -- --sample-count 3` | exits 0, three growth measures per bench | Integrator |
   | allocation tests | writer growth versus build 139; seven ordinary reads and warmed probes allocate nothing | `cargo nextest run -p idiomatic-sh-ryo-tree` | passes | Builder (stub-free), Integrator |
   | price-line instructions by crate | G1 for ryo_tree and the total | item 9 price-root-split.py loop | no BREACH; `CRATE ryo_tree` within +0.2% or `below floor` (gate-nocopy.md:13, :50-60) | Integrator |
   | allocator calls | G3 | item 9 price-malloc-calls.py loop | no BREACH (gate-nocopy.md:15, :94) | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash "$P/short-check.sh" /workspaces/ryo-build/integration` (BUILD.md section 3 step 4) | identical on all 12 | Integrator (bead .26) |
   | lint images `vec`, `vec_ts`, `vec_rust`, `tm` | every file's tree through the SDK; the gate of rows 22 and 33 (sheet.md section 8) | the gate's image build and windows (window-nine, quiet-nine) | gate-compare.py exits 0 | Integrator (bead .27) |
   | python `fillers` provider bench | `FileTree::default()`, `TreeRead::element_count` measure the same thing (sheet.md section 8) | languages' brief | as that brief (benchmarks decision 5's lock) | Integrator |
   | linter parity benches | findings unchanged (covered by short-check.sh and the gate) | the gate (BUILD.md section 3 step 5) | parity scores unchanged | Integrator (bead .27) |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-tree` | the crate entry (`idiomatic.arch/crate`, tm-entries.md:33) |
   | `domain-tree` | the domain spec placement, four public concepts and private numbering (`idiomatic.arch/domain`, tm-entries.md:34) |
   | `idiomatic.arch/internal-package-allowlist` | for tree, `allowed-packages = ["idiomatic-sh-ryo-table", "idiomatic-sh-ryo-measure"]` (tm-entries.md:35) |
   | `no-default-trait-methods` | workspace rule; includes tree (tm-entries.md:297) |
   | `static-domain-interfaces` | workspace rule: no `dyn TreeRead`, `dyn TreeWrite` (tm-entries.md:328) |
   | `no-cell-copies` | workspace rule (tm-entries.md:390) |
   | `test-only-features` | tree’s manifest declares no Cargo features |
   | `service-takes-instruments` | holds `LocateService::new` (tm-entries.md:654) |
   | no ignore | no ignore of any kind; no file-length ignore: every file under 400 lines |

## 4. Checklist

   C = the contracts folder; scripts run from C. Reasons and verifications from REVIEW-CHECKLIST.md (after shared
      fixes).

   | Line | This crate's pass condition | How to verify | Who |
   |---|---|---|---|
   | A1 | api.txt sections | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in order | Builder |
   | A2 | one trait per concept named for its directory | TreeRead, TreeText, TreeWrite, Locate and their private implementation tests (item 5) | Builder |
   | A3 | ports declared by their users | n/a: no port | - |
   | A4 | implementer has everything public | stub and probe type-check | Builder |
   | A5 | everything else private with a reason | api.txt NO LONGER PUBLIC | Builder |
   | A6 | one factory per adapter, only edges call | `LocateService::new(I)`, composed at the edges (`ScanEnv::Locate`, cross-file) | Builder |
   | A7 | built API equals api.txt | item 9 BUILDER listing-diff line prints nothing | Builder |
   | B1 | no public `Option` | `TokenText`, `PropertyText`, `Place::Missing`; `python3 checks/check-plain.py` prints nothing for tree | Builder |
   | B2 | no bare primitives | check-plain.py; `KindSet(pub [MaskWord; 4])` a newtype | Builder |
   | B3 | one definition per concept | `python3 checks/check-types.py` | Builder |
   | B4 | enums list variants, structs fields | build against api.txt | Builder |
   | B5 | no layout word in a signature | `kind_codes -> &[KindBits]` the one raw column, typed, inherent | Builder |
   | C1 | long-lived dependencies through `new` | `Locate` injected through execute's and cross-file's environments | Builder |
   | C2 | no store in a method | `python3 checks/check-di.py` prints nothing for tree | Builder |
   | C3 | methods take only what they act on | each read takes its element; `place_of` takes the bytes and the offset | Builder |
   | C4 | injected types generic | `LocateService<I>` holds the injected kit | Builder |
   | C5 | `dyn` only where crossed once | no `dyn` (`static-domain-interfaces`) | Integrator |
   | C6 | only edges name concrete implementations | names none | Builder |
   | C7 | a fixture implements it in a few lines | the local CallLog; `FileTree` a cheap real value | Builder |
   | D1 | spec matches namespace | `idiomatic.arch/domain` (tm-entries.md:34) | Integrator |
   | D2 | files are concept dir + primitive | `python3 checks/check-files.py "$C"` prints nothing for tree; tree equals item 1 | Builder |
   | D3 | one trait per concept, no I/O | each concept interface.rs plus service.rs | Builder |
   | D4 | no long file, no catch-all name, no ignore | item 9 BUILDER `find` (400 lines) and `git grep` ignore lines print nothing | Builder |
   | D5 | imports only what directions allow | sheet IMPORTS `table, measure` equals MAY IMPORT; `python3 checks/check-graph.py` | Builder |
   | E1 | no open tm-entries.md section 5.15 row | every tree row FIXED | Integrator |
   | E2 | `crate-tree`, `domain-tree` exist | tm-entries.md §5.5 and the Ryo manifest | Integrator |
   | E3 | old-path rules re-listed | n/a: no rule hard-codes an old tree path | - |
   | E4 | new rules drafted | `no-cell-copies`, `test-only-features`, `static-domain-interfaces` | Integrator |
   | F1 | each live gain names a listing item | rows 33 (`TreeWrite`), 22 (`starting_at`/`ending_at`, `child_rows`, `attached_roots`) | Builder |
   | F2 | hot data stays in the store | reads return Copy values or borrowed slices; static | Builder |
   | F3 | allocation and crossing tests listed | `tree_reads_cross_no_owned_cell`, the writer growth test | Builder |
   | F4 | PERF names cells, rule, G1, improvements | Success table | Builder |
   | G1 | benchmarks reaching it still build | images and python `fillers` (`FileTree::default`, `element_count`) | Integrator |
   | G2 | gate stderr keys still produced | n/a: OWNS none, produces no key | - |
   | H1 | owns one thing | "One file's syntax tree." (sheet.md:18) | Builder |
   | H2 | each lever changeable inside one crate | sheet.md section 7 Aim 3 | Builder |
   | H3 | self-contained tests | Use local CallLog and PointLog. Test tree’s own implementations directly. | Builder |
   | H4 | minimal surface | Match the public API to api.txt and the consumer evidence in qa.md. | Builder |
   | I1 | no open choice; DONE WHEN commands | `python3 "$C/checks/check-workorders.py" "$C"` prints nothing for tree | Builder |
   | I2 | moves.tsv covers every file | `python3 checks/coverage.py` 0 failures | Builder |
   | I3 | tests carried or explained | the tip's 10 case rows and the writer growth comparison; parse-layer allocation law belongs to language; no port | Builder |
   | I4 | DONE WHEN commands run as written | item 9 roots and capture inputs, GATE_TAG from the prepared price traces | Builder |
   | I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check 0/0 | Builder |
   | J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
   | J2 | ledger complete | `python3 checks/check-ledger.py` | Builder |
   | J3 | summary matches the listing | spec.md section 5 against api.txt | Builder |
   | K1 | dataflow.dot matches | tree trait and implementation edges in dataflow.dot | Integrator |
   | K2 | dataflow.py passes | `python3 checks/dataflow.py` | Integrator |
   | K3 | probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` 0/0 | Integrator |
   | K4 | moved behavior compiles | fit.rs exercises the visible prefix, decoded reads, bitmap clauses and local implementation tests | Builder |
   | L1 | no language concept | `python3 checks/leaks.py` | Builder |
   | L2 | no rule or linter concept | leaks.py | Builder |
   | L3 | engine names nothing a language declares | names no relation | Builder |
   | L4 | benchmark packs not read | leaks.py + check-graph.py | Builder |
   | M1 | semantic relations need no contract change | the tree's shape is unchanged by a catalog relation | Builder |
   | M2 | nothing assumes the parser | `TreeWrite` is a sink any producer can fill | Builder |
   | M3 | repository-wide answers reachable | per file by nature; nothing blocks them elsewhere | Builder |
   | M4 | an earlier phase could be added | no method assumes the per-file phase | Builder |
   | M5 | nothing semantic folded | api.txt | Builder |
   | N1 | wall time | `P1-wall` in the crate's profile (item 6 PROFILE) | Integrator |
   | N2 | CPU time | `P2-cpu` | Integrator |
   | N3 | phase clocks | n/a: no phase clock | - |
   | N4 | start-up | n/a: not a start-up owner | - |
   | N5 | warm and one edit | n/a: Tree owns no cache or edit orchestration | - |
   | N6 | CPU samples | positive `P6-samples` for ryo_tree on each exercising workload in I11 | Integrator |
   | N7 | off-CPU per point | `off_cpu_ns` in the clock rows of `tree.locate.next_file`, `tree.locate.line_starts` (metered run) | Integrator |
   | N8 | call time per point | clock rows with `calls cpu_ns self_cpu_ns wall_ns` for the two points | Integrator |
   | N9 | latency per point | `p50_ns p90_ns p99_ns max_ns` on the same rows | Integrator |
   | N10 | thread utilisation | n/a: runs no workers | - |
   | N11 | start-up by crate | `P12-startup-ir` in each matching zero-file profile | Integrator |
   | N12 | instructions, G1 | item 9 `PRICE_BY_CRATE=1` loop | Integrator |
   | N13 | inclusive instructions | `P14-inclusive`; each point's counts row carries `calls` | Integrator |
   | N14 | cache misses | `P15-cache-misses` | Integrator |
   | N15 | branch mispredictions | `P16-branch-misses` | Integrator |
   | N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
   | N17 | peak RSS | `P18-peak-rss` | Integrator |
   | N18 | peak heap | `P19-peak-heap` | Integrator |
   | N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls | `P21-alloc-calls` on each workload and allocs on both dedicated allocations rows; item 9 price-malloc-calls loop (G3) | Integrator |
   | N21 | allocated bytes | `P22-alloc-bytes` | Integrator |
   | N22 | allocations independent of N | constant_file_allocations: exactly equal deltas for 256 and 1024 nodes | Builder |
   | N23 | cell crossings | `tree_reads_cross_no_owned_cell` | Builder |
   | N24 | retained bytes | n/a: keeps no answers past the run | - |
   | N25 | page faults | the crate's profile | Integrator |
   | N26 | context switches | the crate's profile | Integrator |
   | N27 | CPU migrations | the crate's profile | Integrator |
   | N28 | system calls | `P29-syscalls`: 0 (domain, no I/O) | Integrator |
   | N29 | file bytes | `P30-io-bytes`: 0 | Integrator |
   | N30 | kept-store size | n/a: Tree persists no kept store records | - |
   | N31 | session counters | n/a: feeds none | - |
   | N32 | node counters | n/a: Tree owns no executor node counters | - |
   | N33 | rows in and out | n/a: its points make no rows (`RowsIn::from(0)`, `RowsOut::from(0)`) | - |
   | N34 | outcomes | n/a: OUTCOMES none (`Place::Missing` is per row) | - |
   | N35 | growth N and 4N | every bench prints the three growth measures | Integrator |
   | N36 | micro-bench covers every method | `tree_read/<method>` (19 direct plus six inherited, enumerated under BENCH), `tree_write/<method>` (12), `locate/*` (2), `tree/write`, `tree/read` | Builder writes, Integrator runs |
   | N37 | rule compile times | n/a: compiles no rules | - |
   | N38 | binary size by crate | `P39-binary-bytes` in build output for every linked image, verify positive mapped symbol bytes | Integrator |
   | N39 | compile time by crate | `P40-compile-s` in build output for the actual Cargo unit, positive duration | Integrator |
   | N40 | tool: clock | a clock row per point in the metered run; none with `InstrumentsOff` | Integrator |
   | N41 | tool: allocations | an allocations row per point | Integrator |
   | N42 | tool: counts | a counts row per point; `tree_enters_every_point` | Builder (test), Integrator |
   | N43 | tool: trace | a trace span per point | Integrator |
   | N44 | tool: instructions | a Callgrind trace at the points holds only them | Integrator |
   | N45 | tool: samples | dedicated samples adapter under controlled perf, balanced FIFO transitions, point calls and raw capture | Integrator |
   | N46 | tool: heap | dedicated heap process: calls, live bytes and blocks, peak bytes and growth at each point | Integrator |
   | N47 | tool: hardware | hardware row at both points; match unsupported fields to the PMU refusal | Integrator |
   | N48 | run counters | n/a: OWNS none, reads no run counter | - |
   | N49 | the kit in every service | `LocateService::new(I)` generic, never `dyn` (`service-takes-instruments`; profiling.py static) | Builder |
   | N50 | typed points | private `TreePoint` in locate/types.rs with `From<TreePoint> for PointName`; convert static names via PointName::from | Builder |
   | N51 | no point per element or row | item 6 PROFILE NOT MEASURED AT A POINT, one line each | Builder |
   | N52 | swappable parts injected | the tree generic at every reader; `Locate` injected (spec.md section 9) | Builder |
   | N53 | only edges pick tools | no allocator counter of its own: dhat (build 139's) as a dev-dependency of the isolated allocation test binaries only | Builder |
   | N54 | zero cost off | composes nothing; default compositions pass `InstrumentsOff`; G1 the gate's | Integrator |
   | N55 | per-step landing-gate line | n/a: no per-step point | - |
   | N56 | PROFILE item complete | `python3 checks/profiling.py static domain/tree` prints nothing | Builder |
   | N57 | IMPORTS names measure | sheet IMPORTS `table, measure`; MAY IMPORT measure | Builder |
   | N58 | no withdrawn profiling design | profiling.py static | Builder |
   | N59 | appears in every per-crate measure | I10–I12 join build, bench, gate workloads and zero-file profiles, validate raw captures | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

Run every builder command in this Bash session. The harness lives at the package path in the worktree.

Expect exit zero and two tab-separated rows from the pinned control, keyed by 256 and 1024, both positive.
Include that file in the test with `include_str!("writer-reference.tsv")`. Parse both keyed counts before the
profiler starts. Translate reference.rs::file literally to the candidate calls, including the warmup, seven reads
per position and both windows. Assert each delta is at most its reference. Carry the receipt into integration.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | see B1 below | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | every test that reaches no stub body passes | `cargo nextest run -p idiomatic-sh-ryo-tree --no-fail-fast` | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | the doc tests pass | `cargo test --doc -p idiomatic-sh-ryo-tree --no-fail-fast` | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()`, and build-notes.md lists it by name as STUB-GAP |
| B5 | every tests.tsv test name is in the crate | see B5 below | prints nothing |
| B6 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-tree --all-targets -- -D warnings` | passes |
| B7 | no file is over the 400-line budget | see B7 below | prints nothing (every file at most 400 lines) |
| B8 | no ignore of any kind | see B8 below | prints nothing |

```bash
# B1: enter the isolated harness, produce reference counts, then compile every target.
cd /workspaces/ryo-build/tree
set -euo pipefail
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
tree=/workspaces/ryo-build/tree/crates/ryo/crates/domain/idiomatic-sh-ryo-tree
cd "$tree"
python3 "$C/domain/tree/reference.py" > "$tree/tests/writer-reference.tsv"
RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-tree --all-targets --all-features --offline
# B2: the public interface equals api.txt.
cargo public-api -p idiomatic-sh-ryo-tree -sss > /tmp/ryo_tree.api \
  && python3 $C/checks/listing-diff.py ryo_tree /tmp/ryo_tree.api "$C"
# B5: every tests.tsv test name is in the crate.
cargo test -p idiomatic-sh-ryo-tree --tests -- --list > /tmp/tree-discovery
# Enumerate named records only inside the table consumed by the discovered succeeds test.
cases="$tree/src/tree_read/service_test.rs"
grep -Eq 'tree_read::.*::succeeds: test$' /tmp/tree-discovery || echo "MISSING tree_read case runner"
rg -qU 'fn succeeds\(\)\s*\{\s*run\(CASES,' "$cases" || echo "MISSING CASES in succeeds"
sed -n '/^const CASES:/,/^];/p' "$cases" | sed -nE 's/^[[:space:]]*name: CaseName\("([^"]*)"\),$/\1/p' > /tmp/tree-cases
cargo test -p idiomatic-sh-ryo-tree --doc -- --list > /tmp/tree-docs
while IFS=$'\t' read -r rev path name dest fate why; do
  case "$name" in
    file_tree_and_writer_are_send_and_sync)
      rg -q 'fn file_tree_and_writer_are_send_and_sync' "$tree/src/tree_read/file_tree/value.rs" || echo "$name";;
    "NodeTable compile_fail,E0603 doctest")
      line=$(rg -n '^\s*/// ```compile_fail,E0603' "$tree/src/tree_read/file_tree/value.rs" | cut -d: -f1 | head -1)
      grep -Eq "file_tree.*::FileTree \(line $line\)" /tmp/tree-docs || echo "$name";;
    "the doc examples of the public calls") # match rustdoc item paths to each example required by tests.tsv
      sed -nE '/^# NO LONGER PUBLIC/q; /::(TreeRead|TreeText|TreeWrite|Locate|FileTree|FileTreeWriter|KindsPresent)::/{
        s/^pub fn .*::(\w+)\(.*/\1/p
      }' "$C/domain/tree/api.txt" | sort -u | while read -r method; do
        grep -Eq "::${method} \(line " /tmp/tree-docs || echo "MISSING doctest $method"
      done;;
    *) awk -F': test$' 'NF == 2 {n=split($1,a,"::"); print a[n]}' /tmp/tree-discovery | grep -Fxq "$name" ||
       grep -Fxq "$name" /tmp/tree-cases || echo "MISSING $name";;
  esac
done < <(tail -n +3 "$C/domain/tree/tests.tsv")
# B7: no file is over the 400-line budget.
find "$tree/src" -name '*.rs' -exec awk 'END { if (NR > 400) print FILENAME }' {} \;
# B8: no ignore of any kind.
python3 "$C/domain/tree/check-lints.py" "$tree"
# Exit zero with empty output for the pinned tables and no other suppressions.
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

Use the integration worktree with the images, collector, profiler and three-pass G1/G3 traces from BUILD.md .26.
Bind GATE_TAG to their tag. Run the rows in order, in one Bash session.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | see I1 below | passes |
| I2 | the doc tests pass | `cargo test --doc -p idiomatic-sh-ryo-tree` | passes |
| I3 | the crate depends on exactly the listed crates | `cargo tree -p idiomatic-sh-ryo-tree -e normal --depth 1` | lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-measure and memchr only |
| I4 | Tastemaker passes on the crate | `tm check` | with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-tree |
| I5 | no old name or forbidden word remains in the crate tree | see I5 below | prints nothing |
| I6 | instructions within +0.2% of build 139 (gate G1) | see I6 below | prints no BREACH line, and each run's `CRATE ryo_tree` line shows delta no more than +0.2% or `below floor` ($GATE_TAG: the tag of the integrator's price-line-run, gate-nocopy.md G1 step 1) |
| I7 | allocator calls within +0.5% of build 139 (gate G3) | see I7 below | prints no BREACH line (G3: allocator calls no more than +0.5%) |
| I8 | findings identical to build 139 | `bash "$P/short-check.sh" /workspaces/ryo-build/integration` | prints findings identical to build 139 on all 12 workloads |
| I9 | the registered performance target and lock family cover both sizes | see I9 below | all 41 benchmarks have both per-element readings and growth-percent for matched arms, exit 0 |
| I10 | the crate appears in every per-crate measure | see I10 below | writes distinct build, bench, workload and zero-file captures, exit 0 |
| I11 | correct profile source for every measure | see I11 below | exits 0 with positive P6 in each workload, linked-image bytes and actual unit seconds |
| I13 | joint screen target and workload identity | see I13 below | S15 meets both absolute fastapi ceilings and both Python time gains, I8 receipts match, every miss is OWED |
| I12 | each Locate point emits every applicable tool | see I12 below | equal answers, zero Off rows, positive calls for both points and the original artifacts validate |

```bash
# I1: enter the joined workspace and run the real tests against the pinned control receipt.
cd /workspaces/ryo-build/integration/crates/ryo
set -euo pipefail
cd /workspaces/ryo-build/integration/crates/ryo
P=/workspaces/ryo-poc-evidence/next/build/ports
C="$P/stage2/contracts"
S="$P/../one-engine/scripts"
CAP=$(mktemp -d)
cargo nextest run -p idiomatic-sh-ryo-tree
# All cases pass, none skipped.
# I5: no old name or forbidden word remains in the crate tree.
if rg 'NodeTable(Builder)?\b|node_table::' crates/domain/idiomatic-sh-ryo-tree -g '*.rs'; then exit 1; fi
# Empty output, exit zero.
# I6: instructions within +0.2% of build 139 (gate G1).
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "$GATE_TAG"
done
# Five successful comparisons. Total and each qualifying non-std share stay within +0.2%.
# I7: allocator calls on the same five workloads.
for p in fastapi dagster hono ripgrep root; do python3 "$S/price-malloc-calls.py" "$GATE_TAG" "$p"; done
# Five MALLOC lines, positive reference counts, each delta at most +0.5%, exit zero.
# I9: price the 25 reads, 12 writes, two Locate methods and two aggregate workloads.
cargo bench -p idiomatic-sh-ryo-tree --bench performance -- --sample-count 3
benchmark-collector bench crate:ryo_tree
# Expect performance/tree locks for all 41 names and three measures per name (123 keys).
# Compare both time-per-element readings and their percentage change against the matched reference keys.
# I10: collect build first, then the library bench and the three language gate images plus root replay.
benchmark-collector build-profile --out "$CAP/build"
benchmark-collector profile crate:ryo_tree --by-crate --observers all --out "$CAP/bench"
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/$work-zero"
done
# All captures exit zero with separate by-crate.json and raw source artifacts.
# I11: check each workload, the matching zero-file request and both original build and bench captures.
for work in fastapi dagster hono ripgrep root; do
  python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/$work" "$CAP/$work-zero" ryo_tree
  jq -e '.kinds["P6-samples"].ryo_tree | .unit == "samples" and (.value | type == "number" and . > 0)' \
    "$CAP/$work/by-crate.json" > /dev/null
done
jq -e '.kinds as $k | ($k["P39-binary-bytes"].ryo_tree | .unit == "bytes" and .value > 0)
  and ($k["P40-compile-s"].ryo_tree | .unit == "s" and .value > 0)' "$CAP/build/by-crate.json" > /dev/null
# Exit zero, every workload has positive attributed samples. P12 comes from its own zero-file request.
# P39 must match symbol sizes in every linked image; P40 must match the actual ryo_tree Cargo unit duration.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Exit zero, original five-tool meter.txt and finalized trace. Keep every artifact with its run.
python3 "$C/checks/profiling.py" static domain/tree
# Exit zero, no diagnostics.
# I12: both Locate points on the four-row README query, isolated tools and one worker.
cd /workspaces/ryo-build/integration/crates/ryo
args=(query run --root languages/rust/tests/fixtures/manifests/packages
      --text 'let f = select name, file, span from "function"; emit f subject file key(span);')
taskset -c 4 ryo "${args[@]}" > "$CAP/off.answer" 2> "$CAP/off.meter"
taskset -c 4 ryo-profile "${args[@]}" > "$CAP/combined.answer" 2> "$CAP/combined.meter"
for tool in allocations heap; do
  taskset -c 4 ryo-profile-alloc --tool "$tool" "${args[@]}" > "$CAP/$tool.answer" 2> "$CAP/$tool.meter"
done
taskset -c 4 valgrind --tool=callgrind --collect-atstart=no --callgrind-out-file="$CAP/callgrind" \
  ryo-profile --tool instructions "${args[@]}" > "$CAP/instructions.answer" 2> "$CAP/instructions.meter"
mkfifo "$CAP/control"
taskset -c 4 perf record -D -1 --control="fifo:$CAP/control" -e cpu-clock:u -F 999 -g -o "$CAP/perf.data" -- \
  strace -f -yy -e trace=write -o "$CAP/transitions" ryo-profile --tool samples --perf-control "$CAP/control" \
    "${args[@]}" > "$CAP/samples.answer" 2> "$CAP/samples.meter"
perf script -i "$CAP/perf.data" > "$CAP/perf-script"
perf stat -e cycles,instructions,cache-misses,branch-misses true 2> "$CAP/pmu-check" || true
if grep -Eiq 'permission|not supported|access denied|not counted|unavailable' "$CAP/pmu-check"; then
  cp "$CAP/pmu-check" "$CAP/pmu-refusal"
fi
python3 "$C/domain/tree/check-points.py" "$CAP"
# Exit zero; four identical rows plus header, silent Off, both points with positive calls for each tool.
# Inspect the closed trace, outermost Callgrind collection and perf control transitions against the raw artifacts.
# I13: read the one-worker pair-screen row and its incoming File::pass calls in the matched fastapi trace.
MECH_PROJECT=fastapi PRICE_BY_CRATE=0 python3 "$S/price-root-split.py" "$GATE_TAG" > "$CAP/pair-screen"
awk -F '|' '/^\| The pair screen / {gsub(/[, ]/,"",$4); ok=($4 ~ /^[0-9]+$/ && $4+0>0 && $4+0<=1455145815)}
END {exit !ok}' "$CAP/pair-screen"
python3 - "$S" "$GATE_TAG" <<'GATE'
import runpy, statistics, sys
from pathlib import Path
scripts = Path(sys.argv[1])
graph = runpy.run_path(str(scripts / "price-callgraph.py"))
base = scripts.parent / "runs/price-line" / sys.argv[2] / "fastapi"
_, traces = graph["gate_passes"](base / "old", base / "entry", "pair screen")
calls = []
for trace in traces:
    _, edges, _ = graph["graph"](trace)
    calls.append(sum(n for (_, callee), (n, _) in edges.items() if callee.endswith("File::pass")))
assert all(calls) and statistics.median(calls) <= 350349, calls
GATE
G="$P/../tm-int/scripts"
gate_tag="gate$(git rev-parse --short=9 HEAD)"
python3 -IB "$G/gate-compare.py" "$gate_tag" nf139
# Exit zero. Compare the Python CPU1 and wall10 cells against their matched build-139 NF.
# Require improvements beyond NF, identical twelve-workload answers and byte-equal replay receipts from I8.

```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| Add a public item or method not on api.txt (`ElementSets` included). |
| Give `TreeRead`, `TreeText`, `TreeWrite` or `Locate` a default body or a `dyn` use. |
| Add an errors.rs. |
| Hand out a raw `&[u16]`/`&[u32]` column publicly. |
| Reallocate a reused `FileTree`'s columns per file. |
| Add a file-length ignore or any other ignore; split by concept instead (sheet.md 5t). |
| Time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-element or per-row loop. |
| Add any Cargo feature, an environment read or a mode argument. |
| Remove a contract. |
| Touch any file outside this crate's folder, the files moves.tsv names and build-notes.md; never edit a contracts page. |

Decisions this build follows: none open (spec.md section 10, decisions 1-12; decision 7 makes `ElementSets` public with
   typed fields; decisions 11 and 12 give the probes).
