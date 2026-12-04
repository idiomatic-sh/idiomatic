# Build outbound/language

BEAD: ryo-fmx3.1.13.23.5.15            WORKTREE: /workspaces/ryo-build/language
BRANCH: claude/ryo-tree-language            PR BASE: claude/ryo-tree-ryoql
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-language  (package idiomatic-sh-ryo-language, library ryo_language)

**What you are building.** ryo_language owns the language contract: what a language crate implements so the engine can
read its files. A language
links two engines, the per-file walk (`WalkUseCase`, with its `Fillers`) and the project read (`ProjectUseCase`); the
crate
wraps the walk once in `NumberedWalk`, so every file is one numbered visit that writes the caller's `ryo_tree::FileTree`
and
lends a `FactSource` whose `fill` writes whole columns into the store's `TableFill`. It also holds the author library
the
nine languages call (14 concepts), the macros (`link!`, `fills!`, `reads!`), the conformance kit
`ryo_language::contract`
(behind `fixtures`) and the outbound port `LanguagePort` with its one adapter, built by `factory::linked(Languages,
I)`. The nine languages import this crate alone (the root re-exports); project, lint and validate call the port.
Through the
constructors (`factory::linked`, `NumberedWalk::new`, `LinkedProject::new`) it is handed the linked languages, the
engines
and the `I: Instruments` adapter.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.15 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.16 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.5.26 | the layer-by-layer integration that runs the INTEGRATOR lines of item 9 | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (1018 listing lines: 693 USE CASES, 234 PORTS, 91 FACTORIES) your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (186 rows) |
| tests.tsv | every test that must pass (102 rows) |
| sheet.md | the evidence: sections 5a-5f (one per-file contract, one linked language, the author surface, the hot path, keys, what stops being public), 5o and 5v (no Option), 5t (files), 5u (domain pattern), 6 (proof), 7 (perf gains), 9 (checks), 10 (decisions 12.1-12.16), and the sections "Reconciled with the other crates' needs" and "Profiling" |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../mechanisms.md | M13: each file's own words stay the reader's, lent with the file |

- The lines that say `dropped: "crate? delete both."` (`LanguagePort::{relations, supports}` and their answer types) are
  the
  instruction and override any line that still names them.
- Your dependencies are the generated stubs (BUILD.md section 3 step 3:
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`, the lock from
  `2a207464c:crates/ryo/Cargo.lock`).
  The stub of a crate whose listing has a `fixtures` feature (table with its `CountingStore`, measure) carries that
  feature (`stub-workspace.py`), so B1 to B3 compile the kit against the stubs.
  Ryo crates you import (6): idiomatic-sh-ryo-table, -tree, -symbols, -relations, -operators, -measure.
  Outside crates (build 139's language crate, unchanged): thiserror =2.0.20, hashbrown =0.17.1, rustc-hash =2.1.3,
  sha2 =0.10.9 and dhat =0.3.3 (optional, `fixtures` only; dhat counts the kit's allocation row, as build 139's
  workspace pins it). Dev: cargo_metadata =0.23.1, cucumber =0.23.0, tokio =1.53.1 (macros, rt),
  trybuild =1.0.120, divan (bench), the crate itself with features ["fixtures"].

Decisions already made (spec.md section 10; build as written):

- 12.1: one per-file contract: the walk; `ParseUseCase` goes. Owner D2 (accepted): the two relations one language alone
  fills leave the catalog; that language declares each as a named relation, read on build 139's named path (the
  surviving programs' named relations, read in the visit; partials kept apart). 12.2: the tree is domain/tree's.
- 12.3: keys are stated once, by the catalog item (`fills!` key clauses checked;
  `fail_key_clause_on_an_undeclared_column`); `KeyedFillItem::KEYS` lists the columns an item has a key body for, and
  `filled_keyed` runs a body only for those (build 139's fillers/service.rs:93).
- 12.5 accepted: one `dyn` call per file and per fill. 12.6: generic per-file provider, erased project entry. 12.7
settled: no store import.
- 12.8: the nine import this crate alone through its re-exports.
- 12.9: `walk_file`, `buffers`, `project_structure` replaced by `open` then `visit`.
- 12.10: `ProjectToRead.notes` holds each file's `FileNote` (writer by `LanguageNumber`); the adapter gives each
  language its own notes alone.
- 12.12: every fill is whole, as build 139 (M49): every column of every row; a `FillItem` body takes no demand; a key
  body runs only for a key the kit's growth harness asks.
- 12.13: `NumberedWalk::new`, `link!` and the nine `linked` answer `Result<_, FixedNamesError>`; the private reads of
  decoded, elements and the project steps answer a value (moves.tsv): no `expect`, no waiver.
- 12.14: a parser failure is the walk's `WalkError::Library`; the numbered visit answers `Unsupported` for any walk
  failure, as build 139 (numbered.rs:141). 12.15: `render` returns one scalar in the file's own words.
- 12.16: `Connection::file_source(file, &I)` is public; the walk passes the kit it holds.
- 12.17: the fixture language is `walk::fixtures::linked<I>(I)`, public behind `fixtures`. 12.18:
  `contract::Collect::new(CountingStore)`. 12.19: `contract::allocations_of_linked` answers `WalkAllocations`;
  `contract::walk` holds the walk cases. 12.20: the kit's six projecting entries take `&impl Instruments`.
- Pick 11: the kit `ryo_language::contract` is listed whole behind `fixtures`, every primitive and `Option` named;
  check-plain
  has no test-only exception.
- Reconciled: moves.tsv claims relations' `kinds/service.rs` and `service_test.rs` into `kind_index/`.
- Describe (owner: "crate? delete both."): `LanguagePort::{relations, supports}` and their answer types go.
- Data flow: `impl Default for Elements`, `impl<Class, Word> Default for RetainedKeyIndex<Class, Word>`, `impl Default
  for
  ShapeIndex` (build 139 derives them) and `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` on `TreesService`.

## 2. Success criteria

| ID | Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|---|
| S1 | Compiles clean | `cargo check --all-targets --all-features` | 0 errors, 0 warnings | Builder (item 9) | in the worktree, against the stubs |
| S2 | Normalized declarations match api.txt; downstream callers compile | `cargo public-api --features fixtures -sss` through `checks/listing-diff.py` | prints nothing (1018 listing lines) | Builder (item 9) | in the worktree |
| S3 | Every tests.tsv test passes | `cargo test --features fixtures` | the 102 rows of tests.tsv, bdd and compile_fail included; none ignored; stub failures listed as STUB-GAP at the Builder step | Builder; Integrator for the full run | worktree; bead .26 |
| S4 | Checklist A-N | section 4 | every line PASS or `n/a` with its reason | Builder and Integrator per row | before done |
| S5 | Findings identical to build 139 | `price-line-run.py` on fastapi, dagster, hono, ripgrep, root; the twelve workloads (`short-check.sh`) | findings equal build 139's on all five or it stops; identical on all twelve | Integrator, gate | after the layer joins |
| S6 | Instructions in this crate (G1) | Callgrind exclusive Ir of `ryo_language`, `price-root-split.py` with `PRICE_BY_CRATE=1` | no more than +0.2% against build 139 on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md REQ-NOCOPY-01) | Integrator | after G1 step 1 |
| S7 | Program total instructions (G1) | the same traces, total Ir | no more than +0.2% on the same five (gate-nocopy.md REQ-NOCOPY-01) | Integrator, gate | as above |
| S8 | Allocator calls (G3) | `price-malloc-calls.py` | MALLOC delta no more than +0.5% on each of the five (gate-nocopy.md REQ-NOCOPY-03) | Integrator | as above |
| S9 | Test-only and real-tool symbols (G4, G5) | `nm --defined-only` over tm, vec, vec_ts, vec_rust, ryo | 0 symbols matching `profile_tools`, `RecordingInstruments`, `Crossings`, `CountingStore`, `dhat` in each (gate-nocopy.md REQ-NOCOPY-04, -05) | Integrator | images built |
| S10 | Bar cells CPU, one worker, Python | window-nine | `median(new) <= median(b139) x (1 + NF)`; dagster 18.167 CPU-s NF 0.75%; Django 8.195 NF 1.30%; pandas 10.260 NF 1.85%; fastapi 1.990 NF 1.67% (gate-outcome.md, the bar table) | Integrator (cold window), gate | quiet window |
| S11 | Bar cells CPU, one worker, TypeScript and Rust | window-nine | as above; hono 0.749 CPU-s NF 1.55% (gate-outcome.md, the bar table); vite 1.327 NF 0.49%; ripgrep 0.394 NF 1.64%; clap 0.462 NF 2.34% | Integrator, gate | quiet window |
| S12 | Bar cells wall and peak (Python, TypeScript, Rust) | window-nine cold | every wall, cpu and peak cell at or below b139's median x (1 + that cell's NF from nf139) | Integrator | quiet window |
| S13 | Bar cells Tastemaker | window-nine | floor only: check CPU 21.476 CPU-s NF 1.11% (gate-outcome.md, the bar table) | gate | quiet window |
| S14 | Bar cells warm rerun and one edit (decision 12.6) | `window-warm.py`, three repetitions | no worse than build 139 re-measured in the same window beyond NF: Django nf139 85.8 ms NF 6.67%, 2,313.2 ms NF 6.05% (gate-outcome.md, the bar table); the same for pandas, fastapi, dagster, hono, vite, ripgrep, clap, check | Integrator | quiet window |
| S15 | The fill share of CPU | the CPU cells above | 13% today (plan 10.4), no worse; rides in the CPU cells | Integrator | with the cells |
| S16 | Per-step seams' landing gate | Callgrind with `InstrumentsOff` | `language.walk`, `.consume`, `.token_words`, `.notes` (per file; also hono and ripgrep for the typescript and rust walks); `language.fill.<relation>`; `language.named`; `language.project.file_rows`, `.file_entries`: each +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | Integrator | with G1 |
| S17 | Expected improvements | none of its own (gate-outcome.md) | - | - | - |
| S18 | Bar-cell rule | every cell | no cell worse than build 139 beyond that cell's measured noise floor, build 139 re-measured in the same window, medians of three passes, NF from nf139; an expected improvement that does not show is OWED (gate-outcome.md "The rule") | gate | quiet window |

Shared vocabulary (FileVisit, FactSource, Fillers, WalkEngine and numbered file types) lives in domain/connection.
The inbound walk imports that vocabulary and defines NumberedWalk and its WalkEngine implementation in walk/numbered/value.rs.
The numbered.rs module contains declarations only. The crate root re-exports NumberedWalk.
The link factory passes walk and instruments to its fallible constructor.

The four route entries take a final mutable Collect. In sorted traversal, finish the syntax digest and canonical IDs
before clearing and reborrowing the collector for semantic rows. Recorder and verifier use identical digest boundaries.
Project supplies ProjectFileRows to the erased per-file entry. Its generic provider writes directly into the concrete
sink. On success drain_into forwards typed rows in emission order and preserves relation, file, cause and missing kind
for partial reports. Discard the sink on failure. SourcePath and inventory FilePath lend their spelling through AsRef.
ProjectAnswer.consulted carries paths. Replay probes their state when it constructs the population proof.

Language fixtures build typed rows supplied by the kit. expected_rows and ManifestExpected::rows read ExpectedRow::RELATION
and call cells on each row in order. Conformance consumes the resulting Fixtures.relations and Fixtures.manifests.

Conformance, conformance_with and project take a final mutable Collect built with the caller’s CountingStore.
Nested reads clear and reborrow it, checking rows through read/read_named. The project_rows helper runs resolution and
manifest readers even for an empty file list. The named corpus recorder writes the verifier’s sorted traversal.

File fills use the lent fact dictionary. NumberedWalk interns the empty spelling, then the checked fixed names in
order and freezes the base. Each worker opens independent fact and named layers and clears both before a visit.
Bind the needed symbol suffix after filling the columns. For C columns count C takes and C submissions.
Construct text kinds from the walk’s spells. TokenLinks enumerates the provider’s actual ordered links.
Supply current reader presence and token-order availability. A reader override wins before native schema selection.
A named read uses the owning declaration for surviving programs, with partials kept by relation, file and kind.
Supply the vocabulary width to FileTreeWriter. Preserve no-fill on invalid coordinates. Decode embedded logical text
including WholeHost.
A generic traversal helper may use a recording writer. Complete walks classify fields and finish on the real writer.
Keep the 41 optional capability mappings and the separate baseline answer. Number fixed terms in DeclarationKind
iteration order with IntoEnumIterator in scope. Use the shared catalog membership bound on generic relation items.

The FileProject supplied per visit carries the caller’s lookup scope. Upgrades section 5 changes no language API
or move row. The Python one-worker CPU cell must improve beyond noise with identical membership rows. The gate
records remaining fastapi observe_entry instructions against 693.3 M. Cross-file dotted-path reuse remains open.
Section 7 uses whole general-relation fills. The I001 rewrite belongs to benchmarks; its fastapi one-worker target
is 0.22 s with identical findings. A narrower import relation or an extra language fill path has no agreed design.

Pass the parser closure and collector into allocations_of_linked once for the suite. Read walked and parser from each
SampleAllocation before comparing block counts. Run the cases serially in an isolated executable with dhat as its
global allocator. Prepare inputs outside both windows.
For each sample pair three warmups, then measure 20 walked reads followed by 20 parser-only read_tree
traversals with the no-output builder in separate block-delta windows. Use identical path, bytes, file id and unwanted notes
and fields. Require walked blocks <= parser-only blocks. The allocating-library control passes and the greedy
per-element reader fails.

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml:
      [package] name = "idiomatic-sh-ryo-language"; [lib] name = "ryo_language"; [lints] workspace = true
      [dependencies] exactly: idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, idiomatic-sh-ryo-symbols,
      idiomatic-sh-ryo-relations,
         idiomatic-sh-ryo-operators, idiomatic-sh-ryo-measure, thiserror, hashbrown, rustc-hash, sha2 (optional),
         dhat = { version = "=0.3.3", optional = true }
      [dev-dependencies] cargo_metadata, cucumber, tokio, trybuild, idiomatic-sh-ryo-measure with
         features ["fixtures"] (`RecordingInstruments`), divan, idiomatic-sh-ryo-language with features ["fixtures"]
      [features] fixtures = ["dep:sha2", "dep:dhat", "idiomatic-sh-ryo-table/fixtures",
         "idiomatic-sh-ryo-measure/fixtures"] only (test support: the kit `ryo_language::contract`, whose `Collect` is
         handed ryo_table's fixture `CountingStore`; the re-exported `RecordingInstruments`, `reports_every_point` and
         `CountingStore`; the fixture language `walk::fixtures::linked`)
      [[test]] name = "bdd", harness = false; [[bench]] name = "performance", harness = false
      No outbound crate (no store), no SDK.
   The src tree (sheet 5t; every file named by its primitive):

   ```text
   idiomatic-sh-ryo-language/
   ├── Cargo.toml                                 # the manifest of this step: exact dependencies, `fixtures` only
   ├── LICENSE                                    # the crate's licence, as at build 139
   ├── README.md                                  # the crate's readme, as at build 139
   ├── benches/                                   # the crate's benches
   │   └── performance.rs                         # the divan bench: every measured method at N and 4N
   ├── tests/                                     # the integration tests
   │   ├── bdd.rs                                 # runs the walk and project acceptance features
   │   ├── compile_fail.rs                        # runs the ui cases
   │   ├── allocation.rs                          # `dhat::Alloc`: the fixture language's walk; a second fill no column
   │   ├── points.rs                              # the services enter every point over `RecordingInstruments`
   │   └── ui/                                    # *.rs + .stderr: 9 cases of this crate, the SDK's 11, decision 12.3's
   └── src/                                       # the crate's source
       ├── lib.rs                                 # pub mod inbound, outbound, domain; the kit behind fixtures; the re-exports
       ├── cases.rs                               # the case harness and `selects!`, behind `fixtures`
       ├── inbound.rs                             # pub mod use_cases
       ├── inbound/use_cases.rs                   # pub mod walk; pub mod project
       ├── inbound/use_cases/walk.rs              # the walk use case's module file
       ├── inbound/use_cases/walk/                # what a language implements per file
       │   ├── interface.rs                       # `WalkUseCase`
       │   ├── constants.rs                       # the walk's constants, as at build 139
       │   ├── service.rs                         # `fills!` and the fill macros
       │   ├── numbered.rs                        # declares value and its test module
       │   ├── numbered/value.rs                  # NumberedWalk implements WalkEngine over the inbound walk
       │   ├── numbered/value_test.rs                   # numbered traversal and vocabulary tests
       │   ├── use_case.rs                        # the walk use case's own code
       │   ├── use_case_test.rs                   # the walk use case's case table
       │   ├── acceptance.feature                 # the walk feature (8 scenarios)
       │   ├── acceptance.rs                      # its runner
       │   ├── fixtures.rs                        # the walk fixtures: `linked`, the fixture language (public, `fixtures`)
       │   ├── fixtures/contract.rs               # the cases every `WalkUseCase` runs
       │   ├── fixtures/kit.rs                    # the conformance kit's module file
       │   └── fixtures/kit/                      # collect, conformance, expected, frozen, reading, routes, ..
       ├── inbound/use_cases/project.rs           # the project use case's module file
       ├── inbound/use_cases/project/             # what a language with manifests implements
       │   ├── interface.rs                       # `ProjectUseCase`
              │   ├── service.rs                         # `reads_manifests`, `absent`, `reads!`, the `ProjectEngine` impls
       │   ├── use_case.rs                        # the project use case's own code
       │   ├── use_case_test.rs                   # its case table
       │   ├── acceptance.feature                 # the project feature
       │   ├── acceptance.rs                      # its runner
       │   ├── fixtures.rs                        # the project fixtures' module file
       │   └── fixtures/contract.rs               # the cases every `ProjectUseCase` runs
       ├── outbound.rs                            # pub mod language
       ├── outbound/language.rs                   # the port's module file
       ├── outbound/language/                     # the outbound port and its one adapter
       │   ├── interface.rs                       # `LanguagePort`
       │   ├── types.rs                           # the port's answers
       │   ├── errors.rs                          # `LanguageError`
       │   ├── factory.rs                         # `linked(Languages, I) -> impl LanguagePort`
       │   ├── adapters.rs                        # the adapters' module file
       │   ├── adapters/linked.rs                 # the linked adapter's module file
       │   ├── adapters/linked/adapter.rs         # `LanguageLinkedAdapter`, pub(crate)
       │   ├── adapters/linked/adapter_test.rs    # the port's contract over `linked`
       │   ├── adapters/linked/constants.rs       # the texts of the port's two `project` refusals, private
       │   ├── fixtures.rs                        # the port fixtures' module file
       │   ├── fixtures/fake.rs                   # the fake port with `connections()`
       │   └── fixtures/contract.rs               # the port's contract cases, run by the linked adapter and the fake
       ├── domain.rs                              # the concept mod lines
       ├── domain/connection.rs                   # the connection concept's module file
       ├── domain/connection/                     # the linked value and the engines' erased twins
       │   ├── interface.rs                       # `Connection`
       │   ├── service.rs                         # `ConnectionService`, `link!`, `catalog_names`, `language_crate_version!`
       │   ├── service_test.rs                    # its cases
       │   ├── errors.rs                          # WalkError and ProjectError for shared contracts
       │   ├── types.rs                           # shared project and walk vocabulary: FileVisit, Fillers, `WalkEngine`, `ProjectEngine`, `NumberedReader`, `FactSource`, `FileProject`, `NumberedFile`, ..
       │   ├── fixtures.rs                        # the connection fixtures' module file
       │   ├── fixtures/growth.rs                 # the growth harness
       │   ├── language_connection.rs             # module file of the value below
       │   ├── language_connection/value.rs       # `LanguageConnection` (+ value_test.rs)
       │   ├── languages.rs                       # module file of the value below
       │   └── languages/value.rs                 # `Languages` (+ value_test.rs)
       ├── domain/<concept>.rs                    # 14 author-library concepts, each with interface.rs, service.rs (+ types.rs,
       │                                          # service_test.rs): builders, decoded, element_reads, expansion_marks, files, flow,
       │                                          # keys, names, notes, project_context, shapes, symbol_table, targets, trees
       ├── domain/fixed_names.rs                  # the fixed-names concept's module file
       ├── domain/fixed_names/                    # checked fixed names
       │   ├── types.rs                           # its types
       │   ├── errors.rs                          # `FixedNamesError`
       │   ├── checked_names.rs                   # module file of the value below
       │   └── checked_names/value.rs             # `CheckedNames<'n>` by `TryFrom<&[NameText]>` (+ value_test.rs)
       └── domain/{completion,diagnostics,flow_table,kind_index,reasons,words}.rs  # private modules as at build 139;
                                                  # kind_index/service.rs gains `kinds!` (about 215 lines)
   ```

   Each author-library concept: `interface.rs` named for its directory (`Builders`, `Decoded`, `ElementReads`, ..) whose
   methods are build 139's public functions, same names, `&self` first, on a unit `<Dir>Service` made by `Default`.
2. MOVE THE CODE (moves.tsv, 186 rows)
   Counts by kind: 81 rewritten + 45 signature + 30 left-behind + 22 path-only + 8 restored-main = 186. Every build 139
   file
   of crates/ryo/crates/language, core/src/outbound/language, sdk/src/resources/languages and sdk/src/domain/language
   has a row.
   Revisions: L = 2a207464c:crates/ryo/crates/language (build 139), K = core/src/outbound/language, S = sdk/src at
   2a207464c,
   M = f4ae3bd802 (main). Destinations are under src/ unless shown.

   | Destination | Source -> kind | What changes |
   |---|---|---|
   | Cargo.toml, LICENSE, README.md, src/cases.rs | L manifest rewritten; LICENSE, cases.rs path-only; README rewritten | item 1's manifest; the README names the two use cases, `LanguagePort`, `link!` and the kit |
   | lib.rs | L/src/lib.rs rewritten; S/resources/languages.rs rewritten | module lines, the exported macros, the kit behind `fixtures`, the re-exports (decision 12.8) |
   | inbound.rs, inbound/use_cases.rs | path-only; signature | `pub mod walk; pub mod project;` (parse goes) |
   | inbound/use_cases/walk.rs, walk/interface.rs, domain/connection/types.rs, domain/connection/errors.rs | walk interface signature; walk vocabulary and fillers/types.rs:34-194 to domain/connection/types.rs; walk error to domain/connection/errors.rs | `WalkUseCase: Fillers` keeps its 10 methods with no default body, walking into `ryo_tree::FileTreeWriter`; `WalkRequest` gains `notes`, `fields`, `naming: LanguageNaming`; `FillItem::fill(file, words, rows)` as build 139 (no demand, 12.12), rows through `&mut impl Rows<Row>`; `KeyedFillItem::KEYS` lists the columns the item has a key body for (12.3); one `WalkError { Unsupported, Library }` with build 139's texts; coverage answers `Coverage`; no Option |
   | inbound/use_cases/walk/service.rs | L/src/domain/fillers/types.rs:195-419 rewritten; S/resources/languages/macros/fills.rs rewritten | the fill macros and `fills!`, which writes `KEYS` from its key clauses, its arms as build 139 (`\|file, words, rows\|`; each key clause checked against `RelationsItem::KEYS` by a const assertion) |
   | inbound/use_cases/walk/use_case.rs, use_case_test.rs, fixtures.rs, acceptance.* | rewritten / signature / path-only (8 scenarios); L parse/acceptance.{feature,rs} rewritten | walks into the caller's `FileTreeWriter`, no tree owned by the language; tests restated on the tree, the run's `Dictionary` and a `TableFill` double; parse's 2 scenarios restated on the walk |
   | inbound/use_cases/walk/constants.rs, fixtures/contract.rs, fixtures/kit.rs, fixtures/kit/** | L parse/constants.rs signature (UNAVAILABLE_CAPABILITY: Why; FIXTURES crate-private); one new; L parse/fixtures.rs, parse/fixtures/**, parse/collect.rs rewritten | the walk's contract cases the nine run; the kit's helpers under the walk. `contract::Collect` (api.txt), made by `Collect::new(CountingStore)`, holds no cells: each row goes to the relation's `CountingStore` writer (`TableWrite::row`) and comes back through `Collect::read` (`CollectedReader`, `CollectedColumn`: `TableRead`, `ColumnRead`); `Collect::fill(relation)` lends the relation's store writer as `&mut dyn TableFill`, so a language's test fills into the kit with no ryo_table dependency; no `words` list, `CollectedWord`, `CollectedRow`, `rows()` or `count()`, and no `chunks`/`to_vec` of cells in frozen, manifests, routes, walked or reading |
   | inbound/use_cases/project.rs and its files | L project files: use_case, use_case_test and fixture contract rewritten (empty file_entries, Unsupported file_rows, injected Collect); interface, types and service adapted (S macros reads.rs, statements.rs) | `ProjectUseCase` with no default body; `file_rows(.., &mut impl RowWriter)` (decision 12.6); `absence_of -> Option` becomes `coverage -> Coverage`; `reads!` (manifests arm) and its statements in project/service.rs |
   | domain/connection/types.rs, inbound/use_cases/project/service.rs | L/src/domain/answers/types.rs:18-31 signature, :151-183 path-only; L/src/domain/answers/service.rs:1-11 signature | `declared::Manifest` (the seal of `ManifestItem`), `Support<R>` and its private `Answer<R>`, `absent<T>(AbsenceCause) -> Support<T>` |
   | domain.rs, domain/connection.rs, connection/interface.rs | 3 new | concept mod lines; `Connection { file_source, fixed, syntax_error_rows, filled, filled_keyed }` public (12.16) |
   | domain/connection/service.rs | L/src/domain/fillers/service.rs:1-99 rewritten; L/src/domain/facts/service.rs:317-341 signature, :96-118 rewritten, :29-35 path-only; S macros catalog.rs, constants.rs rewritten | `file_source(file, &I)` (its `FileSource<W, I>` enters `language.fill.<relation>`), `filled` (with `&Demand`; every column of every row, one column per catalog column in order, at most once per relation per file, 12.12); `filled_keyed` (a key body only for a column of the item's `KEYS`, 12.3); `syntax_error_rows`; `fixed` is the fixed name's place + 1 in the file's own words (M13); `place_word`; `catalog_names`, `language_crate_version!` |
   | domain/connection/types.rs | L parse/named.rs rewritten; L/src/domain/facts/types.rs:1-175, 290-377 rewritten | `NumberedReader::visit` (`WalkRequest`, `WalkError`, `&mut ryo_tree::FileTree`, `&dyn FileProject`); `FileFacts`, `ProjectFacts`, `FactSource::fill(relation, &Demand, &mut Dictionary, &mut dyn TableFill)` |
   | domain/connection/service_test.rs, fixtures.rs, fixtures/growth.rs | L facts/service_test.rs rewritten; L fillers/service_test.rs, fixtures.rs, fixtures/growth.rs signature | restated on `Demand` and a `TableFill` double; growth keys from the catalog item |
   | inbound/use_cases/walk/fixtures/kit/contract.rs | S/resources/languages/contract.rs rewritten | the conformance kit (`conformance`, `conformance_with`), verify-only (`routes_frozen`); `record_routes` and `record_routes_corpus` write; `routes_corpus_frozen` verifies; explicit functions (F11); these six take `&impl Instruments` and enter `language.projection.<relation>` (12.20); `walk`, the walk cases; `allocations_of_linked -> WalkAllocations` through `dhat::HeapStats` (12.19) |
   | domain/connection/language_connection/value.rs, value_test.rs | K/adapters/use_case/connection.rs, S/domain/language/types.rs:30-175, S macros link.rs rewritten; one new | `LanguageConnection` (private fields, Clone, two engines: walk and project), made by `LanguageConnection::new` and `link!(name, walk: .., project: .., instruments: ..)`, which answers `Result<LanguageConnection, FixedNamesError>` (the walk wrapped once in `NumberedWalk`, 12.13) |
   | domain/connection/languages/value.rs, value_test.rs | S/domain/language/types.rs:176-219 rewritten; one new | `Languages(pub Vec<LanguageConnection>)`, the plain list a user writes, with `reads` and `skipped` |
   | inbound/use_cases/walk/numbered.rs, numbered/value.rs, numbered/value_test.rs | L walk/numbered.rs:1-336 rewritten; L/src/domain/facts/service.rs:36-77 rewritten; L walk/numbered.rs:337-356 to numbered/value_test.rs, signature | `NumberedWalk<W, I>`: the one adapter from a walk to the numbered visit (row 5); `new` answers `Result<Self, FixedNamesError>` (12.13); the base of fixed names built as build 139's `base_words` (facts/service.rs:36-77, L18); the reader's own words of each file, cleared per file and lent as `fact_words` (M13); any walk error answered `Unsupported` (12.14) |
   | outbound.rs, outbound/language.rs, interface.rs, types.rs, errors.rs | one new; K files signature | `LanguagePort` moved from core: `walks()` becomes `connections()`, no default body, no `impl for Arc<L>`; `ProjectAnswer`, `ProjectToRead`, `ManifestReading`, `UnknownReasons`, `LinkedNames`; `LanguageError` reasons are `ToolMessage` |
   | outbound/language/factory.rs, adapters.rs, adapters/linked.rs, linked/adapter.rs, constants.rs, adapter_test.rs | K factory.rs, adapter.rs rewritten; adapters.rs, use_case.rs signature; constants.rs path-only; one new | `factory::linked(Languages, I) -> impl LanguagePort`; `LanguageLinkedAdapter` pub(crate), every linked language asked in order; the texts of its two refusals (`TWO_LANGUAGES_UNLISTED`, `OBSERVATION_RECEIPT_DIFFERS`), private; the port's contract over `linked` |
   | outbound/language/fixtures.rs, fixtures/fake.rs, fixtures/contract.rs | K fixtures.rs, fake.rs signature; one new | the fake with `connections()`; the port's contract cases, run by the linked adapter and the fake |
   | domain/<14 author concepts> | `L/src/domain/<module>/**` rewritten (13), `builders/**` path-only + `builders/service.rs` rewritten; module files signature | free functions become `impl <Concept> for <Concept>Service` methods, same names, `&self` first; `elements` -> `element_reads`, `expansions` -> `expansion_marks`, `symbols` -> `symbol_table` (renamed directories) |
   | domain/fixed_names/** | types.rs:1-37, errors.rs path-only; module file, types.rs:38-57, service_test.rs signature; service.rs rewritten | `CheckedNames<'n>` built by `TryFrom<&[NameText]>` (was the free `checked`) |
   | domain/kind_index/** | L kind_index/** path-only; relations' kinds/service.rs rewritten, service_test.rs signature | `kinds!` beside `index_kinds`; its 4 case rows |
   | domain/{completion,diagnostics,flow_table,reasons,words}/** | path-only (diagnostics.rs signature) | private modules as at build 139 |
   | tests/bdd.rs, compile_fail.rs, ui/* | L UI sources and transcripts rewritten to isolate each intended diagnostic; M ui cases restored-main (7); M tests/allocation.rs restored-main; S/tests/ui/* (11 .rs signature, their .stderr rewritten; 2 left behind; `pass_rule_policies` to edges/sdk); one new ui case | bdd runs the walk (10 scenarios) and project features; the main cases restated on `Fillers`, `FillItem`, the tree; the allocation test restated on the walk, alone in its process; the SDK's cases with `ryo_language::` paths, the statement cases on the manifests arm of `reads!`; `fail_key_clause_on_an_undeclared_column` (decision 12.3) |
   | crates/ryo/docs/language-contract.md; crates/ryo/tastemaker/specs/contract/** | rewritten; path-only | the doc re-pointed to ryo_language; the Tastemaker package stays as it is |

   LEFT BEHIND (30 rows):

   | Source | Why |
   |---|---|
   | L parse.rs, parse/interface.rs, parse/types.rs, parse/use_case.rs, parse/errors.rs | `ParseUseCase` replaced by `WalkUseCase` (decision 12.1); one contract, one error |
   | L/src/domain/fillers/service.rs:100-261 | the SPIKE fill counters (`RYO_X_FILLS`), gone |
   | L/src/domain/facts/service.rs (words engine ranges); facts/types.rs:203, 233, 253-264, 278 | the run's words are ryo_symbols' `Dictionary` (a layer over the language's base, M13); `FilledColumns` is `TableFill` |
   | L/src/domain/fillers.rs, facts.rs, application.rs, application/completion.rs, domain.rs, {answers,semantics}.rs, relation_masks.rs | module files replaced; the orphan `relation_masks.rs` |
   | S/domain/language.rs, S/resources/languages/macros.rs | the linked language is this crate's; no `src/macros/` |
   | executor check_session/linked.rs, source.rs:1-65, 70-157 | replaced by `LanguageConnection`; `Source`'s 19 methods are each one engine call |
   | L/src/domain/diagnostics/types.rs (ranges) | domain/tree's |
   | L/src/domain/answers/types.rs (rest), answers/service.rs:12-102, answers/service_test.rs | `ReadItem` and the native semantic readers; its 3 case rows restated over the fill contract |
   | L/src/domain/semantics/**, node_table/** | replaced by scalar render on `FactSource`; `NodeTable` is domain/tree's (12.2) |
   | M's 4 ui cases of the old reader contract | they hold the old reader contract |
   | S/tests/ui/fail_declaration_without_kinds, fail_read_item_written_by_hand (.rs, .stderr) | their subjects go: the syntax arm's `kinds:` clause, `ReadItem` |

3. MATCH THE INTERFACE (api.txt)
   The built crate's generated listing (`--features fixtures`) must equal it.

   | Group | Lines | Items |
   |---|---|---|
   | USE CASES | 693 | `WalkUseCase` and `ProjectUseCase` by their full paths and every type they reach; `Fillers`, `FillItem`, `KeyedFillItem`, `FactSource`, `NumberedReader`, `WalkEngine`, `ProjectEngine`; the author library (14 interfaces and services, made by `Default`); the macros; the re-exports (decision 12.8) |
   | PORTS | 234 | `LanguagePort` (`connections`, `kind_vocabularies`, `linked`, `project`, `project_entries`, `reads_manifest`, `unknown_reasons`) and its answers; the fixtures kit `ryo_language::contract` listed whole behind `fixtures`, every primitive and `Option` named (about 50 named types and the 78 `<Relation>ExpectedRow`), with `routes_frozen`, `record_routes`, `record_routes_corpus`, `routes_corpus_frozen` (each taking `&impl Instruments` and a final `&mut Collect`), `walk`, `allocations_of_linked`; the fixture language `walk::fixtures::linked` |
   | FACTORIES (not a contract) | 91 | `outbound::language::factory::linked`; `LanguageConnection::new`; `NumberedWalk::new` (answers `Result<Self, FixedNamesError>`); `LinkedProject::new`; the services' `Default` impls; `CheckedNames::try_from` |

   No `impl LanguagePort for Arc<L>`; no Option in a public line; no `NodeTable`, `NodeTableBuilder`, `FilledColumns`,
   `FactColumn`, `Wanted`, `FileWords`, `FixedIds` anywhere public; no `pub fn` outside an impl but `absent`,
   `reads_manifests`, `outbound::language::factory::linked` and the conformance kit's free functions behind `fixtures`
   (`contract::conformance`, `routes_frozen`, `grown`, `want_*`, ..., api.txt PORTS): the connection's calls are
   `Connection` methods on `ConnectionService`, a connection is made by `LanguageConnection::new`, checked names by
   `CheckedNames::try_from`.
   `LanguagePoint` and its `From` are public: a language enters eight of its points through the kit it holds.
   Must NOT be public (NO LONGER PUBLIC): the blanket
   `impl<P: ProjectUseCase> ProjectEngine for P` (every project engine is a `LinkedProject` holding the adapter);
   `ParseUseCase` and its twins; `LanguagePort::{relations, supports}` and their answer types (dropped with describe).

4. WIRE ITS DEPENDENCIES
   a) Constructors

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `outbound::language::factory::linked(Languages, I)` | the linked languages (`Languages`), the adapter `I: ryo_measure::Instruments` | the edges (sdk, cli); one adapter, one factory |
   | `LanguageConnection::new(LanguageName, LanguageBuild, W, P)` | the language's name and build, the two engines by value (`W: WalkEngine`, `P: ProjectEngine`), shared inside the connection | `link!` alone (in each language crate) |
   | `NumberedWalk::<W, I>::new(W, I)` | the language's `WalkUseCase`, the adapter; answers `Result<Self, FixedNamesError>` | `link!` |
   | `Connection::file_source(file, &I)` (a call, once per file) | the language's `Fillers::File`, the kit its walk holds | each language's walk |
   | `LinkedProject::<P, I>::new(P, I)` | the language's `ProjectUseCase`, the adapter | `link!` |
   | the 14 author-library services, `ConnectionService` | nothing (unit, `Default`) | the nine languages; per element, no adapter |

   Every collaborator generic (`NumberedWalk<W, I>`, `LinkedProject<P, I>`); `dyn` only once per file
   (`NumberedReader::visit`)
   and once per fill (`FactSource::fill`, `&mut dyn TableFill`), forced by nine languages in one run-time list (decision
   5);
   none on a domain trait.
   b) Never built or reached for here: a tree or a column buffer of the language's own, a dictionary beyond the reader's
   per-file words over its base (M13), a store, a clock, a global or static, an `Instruments` adapter or a real tool,
   the SDK.
   c) No config flags. Only the test-only `fixtures` feature; no environment read; no mode or boolean argument that
   picks an
   algorithm (V14: every bool is a named type: `Expansions`, `LanguageNaming`, `ProjectUse`, `FillCompleteness`,
   `TextCarriage`);
   no `cfg` switch.

   | Build 139 flag in this code | Replaced by |
   |---|---|
   | F11: the kit's `RYO_ROUTES_RECORD`, `RYO_ROUTES_CORPUS`, `RYO_ROUTES_CORPUS_NAME` env reads | `routes_frozen` verifies only; `record_routes(link, dir, name, reason, kit, collect)` and `record_routes_corpus(link, dir, name, roots, corpus, reason, kit, collect)` writes what `routes_corpus_frozen` verifies and are explicit functions; the recorder is the tools-workspace binary `routes-record` |
   | `RYO_X_FILLS` (the SPIKE fill counters) | left behind (moves row fillers/service.rs:100-261) |
   | `WalkRequest.explicit: bool` and the other bools | named types (`LanguageNaming`, ..) set from data |

   Swappable parts taken instead: whole languages, through `WalkEngine` and `ProjectEngine` in `LanguageConnection::new`
   and
   `Languages` in `factory::linked`.
5. WRITE THE TESTS (tests.tsv, 102 rows)
   Counts: 59 restated, 23 carried, 20 new = 102.
   In the names service tests use programs/tests.tsv’s two transferred cases. Resolve hash 7 at two logged
   places to bee/bee and bee/bat, asserting one entity and EntityInTwoSources respectively.
   The mixed-manifest test keeps the readable rows and the failed path’s author and then reads the next language.
   Build reverse-ordered observations containing a repeated path. Check Missing versus Unknown, absent paths and
   stable receipt order. Check both partial/partial_at orders, keeping exactly the first cause and missing value.
   What they cover: the walk use case (3 tests, 12 rows) and project (2); 11 scenarios (walk 8, parse's 2 restated on
   the walk,
   project 1); the contract's domain service files and the author library's; 10 compiler cases (2 restated, 7 restored
   from
   main, 1 new) plus the SDK's 11 moved with the macros (`pass_rule_policies` tests the linter's types: edges/sdk's),
   the statement cases on the manifests arm of `reads!`
   (`fail_relation_defined_by_a_language` is domain/relations');
   the
   allocation test (restored) and its steady-state row (new); the `LanguagePort` contract over the linked adapter and
   the
   fake (new); the conformance kit the nine run (their work order runs it per language); the points test.
   Fakes: the fixture languages (walk/fixtures.rs), the fake `LanguagePort`. Each test by name, grouped by file and what
   it proves:
   File `src/inbound/use_cases/walk/use_case_test.rs` (restated, 3): rows
   a_file_of_words_is_walked_and_lent_with_its_fillers, a...
      `succeeds`, `refuses`, `fails`
   File `src/inbound/use_cases/project/use_case_test.rs` (restated, 2): row a_language_without_manifests_refuses_none
      `succeeds`, `refuses`
   File `src/inbound/use_cases/walk/numbered/value_test.rs` (restated, 1): on ryo_tree::FileTree (form_of)
      `only_a_leaf_has_text_whatever_the_kind`
   File `src/inbound/use_cases/walk/acceptance.feature` (restated, 4): run by tests/bdd.rs
      `Scenario: walk lends a file it reads (outline)`, `Scenario: a fixed word is the same cell in every file of the
      run`,
      `Scenario: parse refuses (outline)`, `Scenario: parse says what the language is (outline)`
   File `src/inbound/use_cases/walk/acceptance.feature` (carried, 6): run by tests/bdd.rs
      `Scenario: a filler with no body for a key writes every row and says so`,
      `Scenario: a filler with a body for a key writes that key's rows (outline)`,
      `Scenario: a relation's rows grow with the file as its catalog item declares`,
      `Scenario: a fill of a declared key writes that key's rows alone, whatever the size of the file`,
      `Scenario: the growth harness rejects a filler weaker than the catalog declares (outline)`,
      `Scenario: walk refuses (outline)`
   File `src/inbound/use_cases/project/acceptance.feature` (carried, 1): run by tests/bdd.rs
      `Scenario: project succeeds (outline)`
   File `src/domain/connection/service_test.rs` (restated, 9): rows a_fixed_word_is_its_place_after_the_empty_text,
   a_fixed_word...
      `succeeds`, `refuses`, `succeeds`, `rejects`, `a_fixed_word_is_its_place_after_the_empty_text`,
      `a_fixed_word_is_the_same_cell_in_every_file_of_the_run`, `a_fixed_word_is_the_word_its_text_interns_to`,
      `a_handle_past_the_fixed_names_fails_the_assertion_of_a_test_build`, `succeeds`
   File `src/domain/fixed_names/checked_names/value_test.rs` (carried, 2): rows
   fixed_names_each_stated_once_are_checked_as_give...
      `succeeds`, `refuses`
   File `src/inbound/use_cases/walk/fixtures/kit/reading_test.rs` (carried, 1): rows
   a_row_is_its_cells_and_a_cause_said_twice_i...
      `succeeds`
   File `src/domain/decoded/service_test.rs` (restated, 1): the author library's decoded concept, called through its
   interface:...
      `succeeds`
   File `src/domain/diagnostics/service_test.rs` (carried, 1): the author library's diagnostics concept, called through
   its inte...
      `succeeds`
   File `src/domain/element_reads/service_test.rs` (restated, 1): the author library's elements concept, called through
   its inte...
      `succeeds`
   File `src/domain/element_reads/types/children/value_test.rs` (carried, 1): the author library's elements concept,
   called thro...
      `succeeds`
   File `src/domain/files/service_test.rs` (carried, 1): the author library's files concept, called through its
   interface: 3 rows
      `succeeds`
   File `src/domain/flow/service_test.rs` (carried, 1): the author library's flow concept, called through its interface:
   3 rows
      `succeeds`
   File `src/domain/flow_table/service_test.rs` (carried, 1): the author library's flow_table concept, called through
   its interf...
      `succeeds`
   File `src/domain/keys/service_test.rs` (restated, 1): the author library's keys concept, called through its
   interface: 3 rows
      `succeeds`
   File `src/domain/names/service_test.rs` (carried, 1): the author library's names concept, called through its
   interface: 2 rows
      `succeeds`
   File `src/domain/notes/service_test.rs` (carried, 1): the author library's notes concept, called through its
   interface: 2 rows
      `succeeds`
   File `src/domain/project_context/service_test.rs` (carried, 1): the author library's project_context concept, called
   through...
      `succeeds`
   File `src/domain/symbol_table/service_test.rs` (restated, 1): the author library's symbols concept, called through
   its interf...
      `succeeds`
   File `src/domain/symbol_table/service_test/storage/test.rs` (carried, 1): the author library's symbols concept,
   called throug...
      `succeeds`
   File `src/domain/targets/service_test.rs` (carried, 1): the author library's targets concept, called through its
   interface: 1...
      `succeeds`
   File `src/domain/trees/service_test.rs` (carried, 1): the author library's trees concept, called through its
   interface: 7 rows
      `succeeds`
   File `src/domain/words/service_test.rs` (carried, 1): the author library's words concept, called through its
   interface: 3 row...
      `succeeds`
   File `tests/ui/fail_manifest_reader_writes_another_relation.rs` (restated, 1): compiler case run
   by tests/compile_fail.rs (.st...
      `fail_manifest_reader_writes_another_relation`
   File `tests/ui/fail_project_missing_a_manifest_relation.rs` (restated, 1): compiler case run by tests/compile_fail.rs
   (.stderr...
      `fail_project_missing_a_manifest_relation`
   File `tests/ui/fail_fillers_missing_a_relation.rs` (restated, 1): a relation added to the catalog stops every
   language until...
      `fail_parse_missing_a_relation`
   File `tests/ui/fail_filler_writes_another_relation.rs` (restated, 1): a FillItem cannot write another relation's rows
   (as fai...
      `fail_reader_writes_another_relation`
   File `tests/ui/fail_walk_reaches_the_tree_layout.rs` (restated, 1): a walk cannot name FileTree's columns (as
   fail_walk_reach...
      `fail_builder_reaches_the_table`
   File `tests/ui/pass_every_filled_relation_answered.rs` (restated, 1): a language answering every Filled relation
   compiles (as...
      `pass_every_relation_answered`
   File `tests/ui/fail_key_clause_on_an_undeclared_column.rs` (new, 1): decision 12.3: a fills! key clause on a column
   the catal...
      `fail_key_clause_on_an_undeclared_column`
   File `tests/allocation.rs` (restated, 1; new, 1): a walk allocates as the parser library does; a second file's
   fill allocates no
   column
      `allocation::language::reading_allocates_as_the_parser_library_does`, `a_second_files_fill_allocates_no_column`
   File `src/domain/connection/service_test.rs` (new, 4): a fill writes every column of every row whatever the demand;
   a named relation writes its declared columns in order (REQ-LANGUAGE-7)
      `a_fill_writes_every_column_of_every_row`, `a_fixed_word_is_its_place_in_each_languages_own_words`,
      `a_fill_crosses_once_per_column`, `a_named_relation_writes_its_declared_columns_in_order`
   File `src/inbound/use_cases/walk/numbered/value_test.rs` (new, 1; restated, 1): fixed names that repeat are refused
   at link, and the refusal prints build 139's text naming the places
      `a_language_whose_fixed_names_repeat_is_refused_at_link`,
      `Scenario: a vocabulary that states a fixed name twice is refused, naming it` (restated as a case row)
   File `src/outbound/language/fixtures/contract.rs` (new, 1): LanguagePort cases run over linked(Languages) and
   the fake: conne...
      `the_language_port_contract`
   File `src/outbound/language/adapters/linked/adapter_test.rs` (new, 4): the contract over linked(Languages) of the
   fixture languages; each language reads only its own notes; the port's two refusals (REQ-LANGUAGE-8)
      `succeeds`, `each_language_reads_only_its_own_notes`,
      `the_port_refuses_two_languages_that_name_different_unlisted_manifests`,
      `the_port_refuses_a_changed_observation_receipt`
   File `src/outbound/language/fixtures/fake.rs` (restated, 1): the contract over the fake (connections in place of
   walks)
      `fake LanguagePort (fixture)`
   File `src/domain/connection/language_connection/value_test.rs` (new, 1): LanguageConnection::clone shares its engines
      `a_connection_clones_and_answers_both_engines`
   File `src/domain/connection/languages/value_test.rs` (new, 1): Languages::reads and skipped over two fixture
   languages
      `reads_and_skipped_over_linked_languages`
   File `src/inbound/use_cases/walk/fixtures/kit/contract.rs` (restated, 1): routes against frozen rows and the growth harness,
   run by ea...
      `conformance / conformance_with (the kit)`
   File `tests/ui/fail_each_without_an_item.rs` (restated, 1): the macros reject this use at compile time, with the
   recorded err...
      `fail_each_without_an_item`
   File `tests/ui/fail_expression_column.rs` (restated, 1): the macros reject this use at compile time, with the
   recorded errors...
      `fail_expression_column`
   File `tests/ui/fail_manifest_item_written_by_hand.rs` (restated, 1): the macros reject this use at compile time, with
   the rec...
      `fail_manifest_item_written_by_hand`
   File `tests/ui/fail_row_with_a_column_of_another_relation.rs` (restated, 1): the macros reject this use at compile
   time, with...
      `fail_row_with_a_column_of_another_relation`
   File `tests/ui/fail_row_with_an_unknown_form.rs` (restated, 1): the macros reject this use at compile time, with the
   recorded...
      `fail_row_with_an_unknown_form`
   File `tests/ui/fail_row_without_a_column.rs` (restated, 1): the macros reject this use at compile time, with the
   recorded err...
      `fail_row_without_a_column`
   File `tests/ui/fail_unknown_statement.rs` (restated, 1): the macros reject this use at compile time, with the
   recorded errors...
      `fail_unknown_statement`
   File `tests/ui/fail_when_branch_without_a_block.rs` (restated, 1): the macros reject this use at compile time, with
   the recor...
      `fail_when_branch_without_a_block`
   File `tests/ui/pass_declared_readers.rs` (restated, 1): the macros accept this use (from the SDK, run...
      `pass_declared_readers`
   File `tests/ui/pass_fills_by_key.rs` (restated, 1): the macros accept this use (from the SDK, run by...
      `pass_fills_by_key`
   File `tests/ui/pass_linked_with_a_walk.rs` (restated, 1): the macros accept this use (from the SDK, r...
      `pass_linked_with_a_walk`
   File `src/inbound/use_cases/walk/fixtures/kit/frozen.rs` (restated, 3): the frozen samples are the routes samples
   (restated w...
      `the_frozen_samples_are_the_routes_samples`, `the_tag_a_failure_names_exists`,
      `a_failure_names_the_tag_and_the_first_differing_line`
   File `src/inbound/use_cases/walk/fixtures/kit/routes.rs` (restated, 4): each declared spelling needs a positive sample
      `missing_declared_spelling_fails`, `positive_spelled_sample_passes`,
      `two_numberings_of_the_same_embedded_segments_give_the_same_rows`, `two_classes_stay_apart`
   File `tests/compile_fail.rs` (carried, 1): ui
      `ui`
   File `src/domain/kind_index/service_test.rs` (restated, 1): succeeds: its 4 succeeds case rows: a language's kinds
   are number...
      `succeeds`
   File `src/inbound/use_cases/walk/use_case_test.rs` (new, 1): with a counting fixture parser: one visit of a file
   parses it on...
      `visit_parses_once_per_file`
   File `tests/ui/fail_walk_missing_capabilities.rs` (restated, 1): a language whose walk does not answer
   `WalkUseCase::capabili`...
      `fail_parse_missing_capabilities`
   File `tests/ui/fail_support_built_without_an_item.rs` (restated, 1): `Support<T>` cannot be built beside the item
   (E0423, pri...
      `fail_support_built_without_an_item`
   File `tests/ui/pass_crate_private_file_model.rs` (restated, 1): a language and its `Fillers::File` model private to
   their cra...
      `pass_crate_private_file_model`
   File `src/domain/builders/service_test.rs` (restated, 1): the builders write the element table as build 139 still
   does (rust,...
      `succeeds (3 case rows)`
   File `src/domain/completion/service_test.rs` (restated, 1): completion over the element table: build 133's case rows
   of a ser...
      `succeeds (1 case rows)`
   File `src/domain/expansion_marks/service_test.rs` (restated, 1): expansion marks: build 133's case rows of a service
   build 13...
      `succeeds (3 case rows)`
   File `src/domain/shapes/service_test.rs` (restated, 1): the expression-shape index: build 133's case rows of a
   service build...
      `succeeds (14 case rows)`
   File `tests/points.rs` (new, 1): the crate's services over `RecordingInstruments` (`RecordingInstruments::new()`) run
   the cra...
      `language_enters_every_point`

6. PROFILE (locked spec: spec.md section 9; read by checks/profiling.py)
   Default compositions pass `InstrumentsOff`.
   TAKES INSTRUMENTS: `factory::linked`, `NumberedWalk::new`, `LinkedProject::new` (api.txt FACTORIES; `link!` hands the
      adapter to the last two)   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or
      `E::Instruments` of its environment; the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the
      product and gate images); the per-file call `Connection::file_source(file, &I)` takes the kit the walk holds, and
      a language enters `language.walk.{syntax,tree,model,recognize,finished}` and
      `language.project.{context,manifest,spread}` through that kit
   POINTS: `language.vocabulary` (`Vocabulary`); `language.open` (`Open`); `language.walk` (`Walk`) (per step);
      `language.walk.syntax` (`WalkSyntax`); `language.walk.tree` (`WalkTree`); `language.walk.model` (`WalkModel`);
      `language.walk.recognize` (`WalkRecognize`); `language.consume` (`Consume`) (per step); `language.token_words`
      (`TokenWords`) (per step); `language.notes` (`Notes`) (per step); `language.fill.<relation>` (`Fill`) (per step);
      `language.named` (`Named`) (per step); `language.projection.<relation>`
      (`Projection`) (entered by the kit's projecting entries through the caller's kit); `language.project` (`Project`);
      `language.project_entries` (`ProjectEntries`);
      `language.project.resolve` (`ProjectResolve`); `language.project.file_rows` (`ProjectFileRows`) (per step);
      `language.project.file_entries` (`ProjectFileEntries`) (per step); `language.project.context` (`ProjectContext`);
      `language.project.manifest` (`ProjectManifest`); `language.project.spread` (`ProjectSpread`);
      `language.open.layer` (`OpenLayer`); `language.walk.clear` (`WalkClear`); `language.vocabulary.freeze`
      (`VocabularyFreeze`); `language.walk.writer` (`WalkWriter`);
      `language.walk.finished` (`WalkFinished`)
   OUTCOMES: each answer counted at its point through `Instruments::outcome` (domain/measure api.txt:45):
      `language.walk` walked / `WalkError::Library` / `WalkError::Unsupported` (api.txt:418-420);
      `language.fill.<relation>` `Fill::Written` / `Fill::Absent` (api.txt:173-175)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      One token word inside that loop: none: per-element
      One row of a fill (`Rows::write` into the columns writer): none: per-row
      One projected row: none: per-element
      Port: `reads_manifest` of one path: none: per-element
      `Languages::reads` (which language reads a path): none: per-element
      Author library (14 unit services: builders, element reads, names, symbols, keys, shapes, ..): none: per-element
   SWAPPABLE PARTS: the language's walk and project (whole languages, swapped by linking another) -> `WalkEngine`,
      `ProjectEngine` through `LanguageConnection::new`, `Languages` through `factory::linked`; every project engine is
      a `LinkedProject` holding the adapter
   OWNS: P34 (fill elements, with languages)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public constructors (`NumberedWalk::new`,
      `LinkedProject::new`, `factory::linked`) with `InstrumentsOff::new()` and its `fixtures`: `walk/visit`,
      `fill/<relation>` and `render` of the fixture language, `project/resolve` and `project/file_rows` of its project,
      and `port/{project, project_entries, reads_manifest, kind_vocabularies}` over `factory::linked`, each at N and 4N
      printing ns-per-element, ns-per-element-4n, growth-percent; the author library's unit services are per element and
      run inside `walk/visit`
   LANDING GATE:
      `language.walk`, `language.consume`, `language.token_words`, `language.notes` (per file): +0.2% instructions or
         less against build 139 on fastapi and dagster, with InstrumentsOff (and on hono and ripgrep for the typescript
         and rust walks).
      `language.fill.<relation>` (per relation per file): +0.2% instructions or less against build 139 on fastapi and
         dagster, with InstrumentsOff; the fill share of CPU (13% today) no worse.
      `language.named` (per demanded relation): +0.2%
         instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      `language.project.file_rows`, `language.project.file_entries` (per project file): +0.2% instructions or less
         against build 139 on fastapi and dagster, with InstrumentsOff.
   MAY IMPORT: table, tree, symbols, relations, operators, measure (idiomatic-sh-ryo-measure); dev:
      idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments), dhat
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool
      inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN: I12, I13, I14

7. HOLD THE PERFORMANCE
   Rows 3, 4, 5, 12, 24, 31, 33, 39, 44, 45, 56 (perf-gains.tsv; sheet.md section 7; rows 3, 31, 33, 45, 56 name
   languages/python too).

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 3 general relations, a loss build 139 carries (fastapi +12%, dagster +16 to +27%; M49; upgrades.md section 7 prices I001 evaluation) | connection/service `filled`: every fill whole, as build 139 (12.12); the contract neither narrows nor widens the loss | `FactSource::fill(.., &Demand, ..)` |
   | 4 project environment only for languages that use it (+25% CPU, +70 MiB without) | declared once at link, read before any file; the merged answer | `WalkEngine::uses_project() -> ProjectUse` |
   | 5 one numbered column visit for all nine (Go 15.78 -> 14.40, hono 1.38 -> 1.29) | `NumberedWalk`: one `visit` per file, one hand-off shape; columns cross through `TableFill::column`, never a row writer across the boundary | `NumberedReader::visit` |
   | 12 fill on first use | `fill` per relation when a step first reads it, at most once per relation per file; `fills_are_complete` kept | `NumberedFile.facts: &mut dyn FactSource` lent for the visit |
   | 24 one provider call per file (dagster 13.18 -> 12.33); no column allocation in steady state | every relation filled from the same lent view; each column taken from the store's spare | `TableFill::take`, `TableFill::column` |
   | 31 binding rules and import sorting read provider facts (1.82 -> 0.87 s) | one fill function per `Filled` relation of the catalog, generated | `Fillers` (`each_relation!`) |
   | 33 child ids placed by parent; model and fact columns deferred (1.83 -> 0.70) | `walk` writes the tree in one pass; fact and model columns built only inside a fill | `TreeWrite` (`enter_node`, `token`, `leave_node`), `FileTreeWriter` |
   | 39 native reads as columns; text cells through a word cache (Django 16.29 -> 13.93) | the file's own words, as build 139's FileWords; the store translates a lent Symbol column once per column through the word cache (M13) | `NumberedFile.fact_words`, `Connection::fixed` |
   | 44 facts as columns; one parse per file (Django 32.46 -> 28.08) | one `visit` per file holds the parse; `fill` writes columns | `NumberedReader::visit`, `FactSource::fill` |
   | 45 21 rules as per-candidate checks (19.93 -> 15.00) | nothing forces a whole-file form | the contract is neutral to rule text |
   | 56 heavy rules start from a cheap decisive test on a filled fact | nothing forces a whole-file form | the contract is neutral to rule text |

   Mechanisms you must not change (mechanisms.md): M49 every fill writes every column of every row; M13 the
   `Dictionary` a language fills is the file's own words, cleared per file; the store translates on lend.
   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | findings on the five | `PRICE_COMPARE_TAG=<tag> python3 .../price-line-run.py REV OUTDIR cg fastapi dagster hono ripgrep root` (item 9) | Integrator |
   | G1 | the `PRICE_BY_CRATE=1` loop of item 9 over the five | Integrator |
   | G3 | the `price-malloc-calls.py` loop of item 9 | Integrator |
   | G4, G5 | the `nm` loop of item 9 over tm, vec, vec_ts, vec_rust, ryo | Integrator |
   | CPU, wall, peak cells (Python, TypeScript, Rust) | `window-nine.sh <tag> ... cold` then `window-table.py <tag>-new` (item 9) | Integrator |
   | warm and one-edit cells | `window-warm.py <tag>-new OUTDIR django pandas fastapi dagster hono vite ripgrep clap check`, three repetitions (item 9) | Integrator |
   | landing-gate lines | the G1 traces with `InstrumentsOff`, fastapi and dagster (and hono, ripgrep for the walks) | Integrator |
   | allocation | `cargo test -p idiomatic-sh-ryo-language --test allocation -- --test-threads=1`, alone in its process | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | benches/performance.rs (divan): `walk/visit`, `fill/<relation>`, `render`, `project/resolve`, `project/file_rows`, `port/{project, project_entries, reads_manifest, kind_vocabularies}` | each public use case and port method alone is no slower and grows no worse than linearly; held by the `performance/language` Asymptote lock | `cargo bench -p idiomatic-sh-ryo-language --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent | Builder compiles it; Integrator runs it |
   | the crate's profile | every per-crate measure reports `ryo_language` | `benchmark-collector profile crate:ryo_language --by-crate --observers all --out /tmp/ryo_language-profile` then `profiling.py outputs` | no `MISSING` line | Integrator |
   | each language's provider bench (`benchmarks/provider/bench.rs`), python `fillers`, python and typescript `manifest_reading` | parsing and filling cost per language through `WalkEngine` and `Project` | the languages' work order (the languages sheet restores or retires them; `fillers` gains its `[[bench]]` and Asymptote lock there) | as that work order states | Integrator (languages, .20) |
   | allocation test (`tests/allocation.rs`, `dhat::Alloc`) | a walk allocates as the parser library does; a second file's fill allocates no column | `cargo test -p idiomatic-sh-ryo-language --test allocation -- --test-threads=1` | passes, alone in its process | Integrator |
   | the conformance kit (`ryo_language::contract`) | each of the nine meets the contract (routes against frozen rows, the growth harness) | run per language by the languages' work order | passes per language | Integrator (languages) |
   | price lines by crate (Callgrind) | exclusive Ir of `ryo_language` and allocator calls | the `PRICE_BY_CRATE=1` and `price-malloc-calls.py` loops of item 9 | within +0.2% and +0.5% on each | Integrator |
   | lint images `vec`, `vec_ts`, `vec_rust`, `tm` | the measure of rows 3 to 44; they reach this crate through the SDK | built by the gate's images.sh | build unchanged | Integrator, gate |
   | twelve-workload findings | the engine gives build 139's findings | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <rev>` | every step PASS | Integrator after the layer, gate |
   | Ruff, Oxlint, Clippy parity | every fill a rule reads answers as before | `python3 $EVIDENCE/build/one-engine/scripts/three-scores.py gate<rev>` (benchmarks/brief.md DONE WHEN) | prints SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | gate |
   | bar-table windows | the cells of the Success table | the `window-nine.sh` and `window-warm.py` lines of item 9 | every cell at build 139 or better beyond its noise floor | Integrator |

   The gate reads no stderr key or tracing event of this crate (build 139's language code writes none).

8. TASTEMAKER (tm-entries.md)

   | Entry | What it holds |
   |---|---|
   | `crate-language` | (section 2): the crate at crates/outbound/idiomatic-sh-ryo-language. |
   | `nu-hex-language` | (section 2): nu-hex 0.4.0 for outbound. |
   | `internal-package-allowlist` | (section 2): allowed-packages = table, tree, symbols, relations, operators, measure. |
   | `collection-members` | (section 3, re-pointed): `ryo_language::FillItem` for relations, `ManifestItem` for manifests and links. |
   | `no-default-trait-methods` | (section 3, re-pointed to this crate). |
   | the compiler-ui template | with its ui-case minimum at the 8 `fail_*` cases of sheet section 6. |
   | the allocation-test template | at tests/allocation.rs. |
   | `service-takes-instruments` | , `instruments-composed-at-edge`, `no-local-timing` (section 10b). |

## 4. Checklist

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts.

| # | Check | How you verify it for this crate | Builder or Integrator |
|---|---|---|---|
| A1 | api.txt has exactly USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt:42 USE CASES, :703 PORTS, :875 FACTORIES, :975 NO LONGER PUBLIC | Builder |
| A2 | each use case one trait named like its directory; nothing else public but reachable types | `WalkUseCase`, `ProjectUseCase` by full path (api.txt:42-702); the author library and re-exports public by decision 12.8 | Builder |
| A3 | each port declared by the crate that uses it | `LanguagePort` declared here (api.txt:703-), used by project, lint and validate | Builder |
| A4 | everything an implementer needs for a port is public | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| A5 | everything else private, with a reason under NO LONGER PUBLIC | api.txt:975-: each private item with its reason | Builder |
| A6 | one factory per adapter; only edges call factories | one adapter, one factory: `factory::linked`; only edges call it | Builder |
| A7 | built public API equals api.txt line for line | item 9 BUILDER: `cargo public-api ... --features fixtures -sss` through `checks/listing-diff.py ryo_language` prints nothing | Builder |
| B1 | no `Option` public anywhere | `python3 C/checks/check-plain.py C` prints nothing for outbound/language | Builder |
| B2 | no bare primitives in public signatures or fields | `python3 C/checks/check-plain.py C` prints nothing for outbound/language | Builder |
| B3 | one definition per concept; every type in exactly one listing | `python3 C/checks/check-types.py C` prints nothing for outbound/language | Builder |
| B4 | every enum lists its variants, every struct its fields | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| B5 | no layout word in a signature | no `NodeTable`, `FilledColumns`, `FactColumn` in a signature (api.txt:16; sheet section 9) | Builder |
| C1 | long-lived dependencies injected once, through `new` | engines into `LanguageConnection::new`, the adapter into the three constructors, `Languages` into `linked` (item 4) | Builder |
| C2 | no use-case or port method takes or returns the worker's store | `python3 C/checks/check-di.py C` prints nothing for outbound/language | Builder |
| C3 | methods take only what they act on, plus lent dictionary and writers | `visit` takes the request, the tree and the lent words only | Builder |
| C4 | injected types generic; more than three dependencies means one environment trait | `NumberedWalk<W, I>`, `LinkedProject<P, I>` generic; no environment trait needed (two dependencies) | Builder |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | one `dyn` per file (`visit`) and per fill (`FactSource::fill`), decision 5; none on a domain trait | Builder |
| C6 | only edges name concrete implementations | `LanguageConnection::new` called by `link!` alone; no concrete language named here | Builder |
| C7 | a fixture can implement each use case and port in a few lines; a test drives the crate through fakes | tests `the_language_port_contract` over `linked` and the fake, `succeeds` (adapter_test.rs) pass | Builder |
| D1 | the crate's spec matches its namespace | nu-hex 0.4.0 (outbound): tm-entries.md `nu-hex-language` | Builder |
| D2 | every destination path is a concept directory plus a primitive file name | `python3 C/checks/check-files.py C` prints nothing for outbound/language | Builder |
| D3 | each concept's behaviour one trait in interface.rs, implemented in service.rs | each concept dir of item 1 has one trait in interface.rs implemented in its service.rs | Builder |
| D4 | no file over the length rule; no catch-all names | sheet 5t's file budgets (walk/service.rs about 306 lines, project/service.rs about 380); item 9 INTEGRATOR `tm check` passes | Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | `python3 C/checks/check-graph.py C` prints nothing for outbound/language | Builder |
| E1 | no open row in tm-entries.md section 5.15 for the crate | tm-entries.md section 5.15 V14, V27, V30, V59, V70, V71, V86 FIXED; section 3's re-point done at tm-entries.md:113-114 | Builder |
| E2 | `crate-<name>` and its spec entry exist in tm-entries.md at the new path | tm-entries.md `crate-language`, `nu-hex-language`, the allowlist with `idiomatic-sh-ryo-measure` | Builder |
| E3 | any rule hard-coding an old path has its new version | tm-entries.md `no-default-trait-methods`, `collection-members` and the ui templates name the new path | Builder |
| E4 | every new rule the crate relies on is drafted | the rules of item 8 are drafted in tm-entries.md (section 3, 10b) | Builder |
| F1 | every live gain names an item on the listing that keeps it | each row of item 7 names the listing item that keeps it | Builder |
| F2 | hot data stays in the store: readers borrow, cursors Copy, no owned cell lists | columns cross whole through `TableFill`; nothing per cell; test `a_fill_crosses_once_per_column` passes | Integrator |
| F3 | allocation and crossing tests listed where the crate touches hot data | tests.tsv rows tests/allocation.rs (2) and `a_fill_crosses_once_per_column` exist and pass | Integrator |
| F4 | the work order names the gate cells, the bar-cell rule, G1 +0.2%, and every expected improvement | the Success table: the cells, the bar-cell rule, G1 +0.2%, "none of its own" | Builder |
| G1 | every benchmark that reaches the crate still builds and measures the same thing | provider benches are the languages'; the lint images untouched; `benches/performance.rs` builds | Builder |
| G2 | stderr keys and tracing events the gate reads are still produced | the gate reads no stderr key or tracing event of this crate (item 6b) | Builder |
| H1 | "Owns" is one thing, without "and" | sheet.md section 1: "The language contract" | Builder |
| H2 | each perf lever could be changed inside this crate alone | levers L26, L27 inside a language; L9, L10, L19, L41 other crates'; L28 additive by design | Builder |
| I1 | no open choice; every DONE WHEN line starts with a command | `python3 C/checks/check-workorders.py C` prints nothing for outbound/language | Builder |
| I2 | moves.tsv covers every file of the concept, paths and ranges real | `python3 C/checks/coverage.py C` prints nothing for outbound/language | Builder |
| I3 | tests.tsv carries every old test or says why; contract tests for each port | tests.tsv 102 rows carried or restated with reasons; the port's contract over the adapter and the fake | Builder |
| I4 | every DONE WHEN command runs as written, its result stated | run each item 9 line as written; each prints its stated result | Builder |
| I5 | the contracts still compile together | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| J1 | every quoted signature matches the code at its revision | `python3 C/checks/check-quotes.py C` prints nothing for outbound/language | Builder |
| J2 | the ledger has no trait without a fate | `python3 C/checks/check-ledger.py C` prints nothing for outbound/language | Builder |
| J3 | the spec matches the listing | spec.md section 5 shows the three constructors taking the adapter, `LanguagePoint` and the sizes as api.txt does | Builder |
| K1 | the crate's nodes and edges in dataflow.dot match its listing | dataflow.dot: the port, the engines, `LinkedProject`, `NumberedWalk`, their factories, `factory::linked` | Builder |
| K2 | checks/dataflow.py passes | `python3 C/checks/dataflow.py C` prints nothing for outbound/language | Builder |
| K3 | the composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace, `-D warnings`: 0 errors 0 warnings | Integrator |
| L1 | no language concept outside languages/ | `python3 C/checks/leaks.py C` prints nothing for outbound/language | Builder |
| L2 | no linter or benchmark rule concept | `python3 C/checks/leaks.py C` prints nothing for outbound/language | Builder |
| L3 | every relation, kind and word is declared by a language | relations come from the catalog (`Fillers` generated per `Filled` relation); `python3 C/checks/leaks.py C` prints nothing | Builder |
| L4 | benchmark packs live only under tools/ and languages/*/benchmarks/ | `python3 C/checks/leaks.py C` prints nothing for outbound/language | Builder |
| M1 | a new family of semantic relations needs no contract change | a new relation is a catalog item and a generated fill; no contract shape change | Builder |
| M2 | nothing assumes a relation is filled by the parser | a relation need not come from the walk (`FactSource::fill` answers any source) | Builder |
| M3 | repository-wide answers can reach the rules | the project path (`ProjectUseCase`, `LanguagePort::project`) answers repository-wide | Builder |
| M4 | a whole-program phase before the per-file one could be added | `ProjectUseCase::resolve` runs once per run before the files | Builder |
| M5 | nothing semantic is folded or dropped | `SemanticSession` folded into scalar render on `FactSource`; nothing dropped | Builder |
| N1 | wall time P1 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N2 | CPU time P2 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N3 | phase clocks P3 under build 139's names | n/a: produces no phase clock (profiling.md section 3, P3 `n`) | - |
| N4 | start-up P4 | n/a: no start-up of its own (P4 `n`) | - |
| N5 | warm and one edit P5 | n/a: no warm or edit figure of its own (P5 `n`); the warm cells are held in item 9 | - |
| N6 | CPU samples P6 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N7 | off-CPU P7 at every point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N8 | call time P8 at every point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N9 | latency distribution P9 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers (P11 `n`) | - |
| N11 | start-up by crate P12 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N12 | instructions P13; +0.2% G1; `PRICE_BY_CRATE=1` in the brief | item 9 INTEGRATOR: the `PRICE_BY_CRATE=1` loop exits 0 with CRATE ryo_language within +0.2% on each | Integrator |
| N13 | inclusive instructions and calls P14 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N14 | simulated cache misses P15 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N15 | branch mispredictions P16 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N16 | hardware counters P17 (or `unsupported`) | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N17 | peak RSS P18 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N18 | peak heap P19; G2 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N19 | heap at peak by crate P20 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N20 | allocator calls P21; G3 +0.5% | item 9 INTEGRATOR: the `price-malloc-calls.py` loop exits 0 (G3); `profiling.py outputs` shows it in `P21-alloc-calls` | Integrator |
| N21 | allocated bytes P22 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N22 | allocations independent of N P23: an allocation test | tests.tsv `a_second_files_fill_allocates_no_column`: the per-file count constant at N and 4N files | Integrator |
| N23 | cell crossings P24: a crossing test | tests.tsv `a_fill_crosses_once_per_column`: C take and C column calls, nothing per row | Integrator |
| N24 | retained bytes P25 as a DONE WHEN line | n/a: keeps no answers past the run (P25 `n`) | - |
| N25 | page faults P26 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N26 | context switches P27 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N27 | CPU migrations P28 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N28 | system calls by crate P29 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N29 | file bytes by crate P30 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N30 | kept-store size P31 | n/a: keeps no records (P31 `n`) | - |
| N31 | session counters P32 keep build 139's names | n/a: feeds no session counter (P32 `n`) | - |
| N32 | node counters P33 | n/a: counts no node runs (P33 `n`) | - |
| N33 | rows in and out P34 at row-making points | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N34 | outcomes P35 counted at a point | OUTCOMES: `language.walk` walked / `WalkError::Library` / `Unsupported`; `language.fill.<relation>` `Fill::Written` / `Fill::Absent`; `profiling.py outputs` shows their counts | Integrator |
| N35 | growth P36: N and 4N | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N36 | micro-bench P37 over every public method | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N37 | per-rule compile and case times P38 | n/a: compiles no rules (P38 `n`) | - |
| N38 | binary size by crate P39 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N39 | compile time by crate P40 | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N40 | tool: clock rows per point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N41 | tool: allocations rows per point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N42 | tool: counts; tests.tsv has `<crate>_enters_every_point` | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N43 | tool: trace span per point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N44 | tool: instructions at the points | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N45 | tool: samples markers | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N46 | tool: heap row per point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N47 | tool: hardware row per point | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |
| N48 | run counters read only through the adapter; 0 under `InstrumentsOff` | n/a: reads none of build 139's run counters (sheet section 8) | - |
| N49 | every crossed constructor takes `I: Instruments`, generic | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N50 | typed points: `<Crate>Point` and its `From` | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N51 | no point inside a per-cell/row/element/token loop | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N52 | every part worth swapping injected through `new` | SWAPPABLE PARTS: whole languages through `WalkEngine`, `ProjectEngine`, `Languages` = spec.md section 9 | Builder |
| N53 | only edges pick the tools; no clock, counter or span in the crate | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N54 | zero cost off: G1, G4, G5 | item 9 INTEGRATOR: the `nm` loop exits 0 after inspecting all five images; G1 loop within +0.2% | Integrator |
| N55 | each per-step point has its landing-gate line | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N56 | the PROFILE block with its labels and DONE WHEN | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name `measure` | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N58 | no withdrawn profiling design on the listing | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N59 | the crate appears in every per-crate measure | item 9 INTEGRATOR: `profiling.py outputs /tmp/ryo_language-profile --crate ryo_language` prints no MISSING line for it | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | see B1 below | exits 0 with no warning |
| B2 | normalized declarations match api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | the crate's tests pass | see B3 below | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | clippy passes with warnings as errors | see B4 below | exits 0 |
| B5 | no withdrawn per-file twin, layout or word name is left | see B5 below | prints nothing |
| B6 | the profiling contract holds in the sources | see B6 below | prints nothing |

```bash
# B1: the crate compiles with every warning as an error.
RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-language --all-targets --all-features --offline

# B2: compare normalized declarations. B1 and the downstream integration build check the rest.
# Include a_fresh_language_compiles_and_lacks_no_part and the languages’ constant fixture rows.
cargo public-api -p idiomatic-sh-ryo-language --features fixtures -sss > /tmp/ryo_language.api && python3 $C/checks/listing-diff.py ryo_language /tmp/ryo_language.api

# B3: the crate's tests pass.
cargo test -p idiomatic-sh-ryo-language --features fixtures --no-fail-fast

# B4: clippy passes with warnings as errors.
cargo clippy -p idiomatic-sh-ryo-language --all-targets --all-features -- -D warnings

# B5: no withdrawn per-file twin, layout or word name is left.
git grep -n -E 'ParseUseCase|NumberedVisit|NumberedFacts|FileRelations|ParseEngine|NodeTable|FilledColumns|FileWords|FixedIds|Wanted::|RYO_ROUTES' -- crates/ryo/crates/outbound/idiomatic-sh-ryo-language

# B6: the profiling contract holds in the sources.
python3 $C/checks/profiling.py static outbound/language
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the crate's tests pass | see I1 below | passes the 102 rows of tests.tsv, bdd and compile_fail included; none ignored |
| I2 | the allocation and crossing tests pass, alone in their process | see I2 below | passes, alone in its process |
| I3 | the crate depends only on its listed crates | see I3 below | prints itself, table, tree, symbols, relations, operators, measure only |
| I4 | no withdrawn per-file twin, layout or word name is left | see I4 below | prints nothing |
| I5 | Tastemaker passes on the crate | see I5 below | passes crate-language, nu-hex-language, the allowlist, no-default-trait-methods and the re-pointed entries with no new violation |
| I6 | findings equal build 139's on the five price workloads | see I6 below | prints findings equal to build 139's on all five or it stops (<tag>, REV and OUTDIR are the gate's, gate-nocopy.md G1) |
| I7 | instructions in the crate within +0.2% of build 139 (G1) | see I7 below | exits 0: CRATE ryo_language delta no more than +0.2% on each (G1) |
| I8 | allocator calls within +0.5% of build 139 (G3) | see I8 below | exits 0: MALLOC delta no more than +0.5% on each (G3) |
| I9 | no test-only or real-tool symbol in the images (G4, G5) | see I9 below | exits 0 after inspecting all five images (G4, G5) |
| I10 | every bar-table cell holds against build 139 | see I10 below | prints every wall, cpu and peak cell of new at or below b139's median x (1 + that cell's NF from nf139) on Python, TypeScript and Rust |
| I11 | warm rerun and one edit no worse than build 139 | see I11 below | prints, over three repetitions with medians against build 139 re-measured in the same window, the warm and one-edit cells no worse beyond each cell's nf139 noise floor |
| I12 | the bench runs and prints its growth measures | see I12 below | exits 0 and prints the three growth measures for each bench |
| I13 | the crate's profile is written | see I13 below | exits 0 and writes /tmp/ryo_language-profile/by-crate.json |
| I14 | the crate is in every per-crate measure | see I14 below | prints nothing |

```bash
# I1: the crate's tests pass.
cargo test -p idiomatic-sh-ryo-language --features fixtures

# I2: the allocation and crossing tests pass, alone in their process.
cargo test -p idiomatic-sh-ryo-language --test allocation -- --test-threads=1

# I3: the crate depends only on its listed crates.
cargo tree -p idiomatic-sh-ryo-language --edges normal --depth 1 | grep 'idiomatic-sh-ryo'

# I4: no withdrawn per-file twin, layout or word name is left.
git grep -n -E 'ParseUseCase|NumberedVisit|NumberedFacts|FileRelations|ParseEngine|NodeTable|FilledColumns|FileWords|FixedIds|Wanted::' -- crates/ryo/crates

# I5: Tastemaker passes on the crate.
tm check crates/ryo

# I6: findings equal build 139's on the five price workloads.
PRICE_COMPARE_TAG=<tag> python3 $S/price-line-run.py REV OUTDIR cg fastapi dagster hono ripgrep root

# I7: instructions in the crate within +0.2% of build 139 (G1).
for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py <tag> || exit 1; done

# I8: allocator calls within +0.5% of build 139 (G3).
for p in fastapi dagster hono ripgrep root; do python3 $S/price-malloc-calls.py <tag> $p || exit 1; done

# I9: no test-only or real-tool symbol in the images (G4, G5).
for i in tm vec vec_ts vec_rust ryo; do
  symbols=$(nm --defined-only "OUTDIR/$i") || exit 1
  case "$symbols" in
    *profile_tools*|*RecordingInstruments*|*Crossings*|*CountingStore*|*dhat*) exit 1 ;;
  esac
done

# I10: every bar-table cell holds against build 139.
bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash $G/window-nine.sh <tag> "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=OUTDIR@REV" cold && python3 $G/window-table.py <tag>-new

# I11: warm rerun and one edit no worse than build 139.
bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh timing python3 $G/window-warm.py <tag>-new OUTDIR django pandas fastapi dagster hono vite ripgrep clap check

# I12: the bench runs and prints its growth measures.
cargo bench -p idiomatic-sh-ryo-language --bench performance -- --sample-count 3

# I13: the crate's profile is written.
benchmark-collector profile crate:ryo_language --by-crate --observers all --out /tmp/ryo_language-profile

# I14: the crate is in every per-crate measure.
python3 $C/checks/profiling.py static outbound/language && python3 $C/checks/profiling.py outputs /tmp/ryo_language-profile --crate ryo_language
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| keep `ParseUseCase` or any of its twins beside the walk |
| give the language a tree or a column buffer of its own, or a dictionary beyond the reader's per-file words over its base (M13) |
| put a `dyn` call per row or per node on the per-file path |
| add a default trait body |
| re-export through the SDK |
| import the store |
| add a public item or an `Option` |
| add a free `pub fn` |
| drop a designed member without the successor api.txt names |
| read an environment variable in the kit (F11), or add a cargo feature other than `fixtures` |
| time, count or trace anything outside the injected adapter, import ryo_profile, or build an adapter or a tool here |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| use `Option` in a public signature, a bare primitive, or any lint waiver (`#[allow]`, `#[expect]`, an allow list) |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
