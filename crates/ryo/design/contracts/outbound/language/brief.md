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
nine languages call (14 concepts), the macros and the outbound port built by factory::linked.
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
| api.txt | the exact public interface in USE CASES, PORTS and FACTORIES your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (198 rows) |
| tests.tsv | every test that must pass (124 rows: 105 of this crate, 19 of the checks crate) |
| sheet.md | the evidence: sections 5a-5f (one per-file contract, one linked language, the author surface, the hot path, keys, what stops being public), 5o and 5v (no Option), 5t (files), 5u (domain pattern), 6 (proof), 7 (perf gains), 9 (checks), 10 (decisions 12.1-12.16), and the sections "Reconciled with the other crates' needs" and "Profiling" |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../mechanisms.md | M13: each file's own words stay the reader's, lent with the file |

- The lines that say `dropped: "crate? delete both."` (`LanguagePort::{relations, supports}` and their answer types) are
  the
  instruction and override any line that still names them.
- Your dependencies are the generated stubs (BUILD.md section 3 step 3:
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`, the lock from
  `2a207464c:crates/ryo/Cargo.lock`).
  Declare no Cargo features. Normal and dev dependencies use only production interfaces. Each test owns its doubles.
  The promises the nine languages share are the checks crate of step 1a, built beside this crate.
  Ryo crates you import (6): idiomatic-sh-ryo-table, -tree, -symbols, -relations, -operators, -measure.
  Outside crates (build 139's language crate, unchanged): thiserror =2.0.20, hashbrown =0.17.1, rustc-hash =2.1.3,
  Dev dependencies: sha2 =0.10.9, dhat =0.3.3, cargo_metadata =0.23.1, cucumber =0.23.0, tokio =1.53.1 (macros, rt),
  trybuild =1.0.120, divan (bench).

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
- D8. The manifest declares zero features. All tests, mocks, oracles and allocation controls are local.
- Reconciled: moves.tsv claims relations' `kinds/service.rs` and `service_test.rs` into `kind_index/`.
- Describe (owner: "crate? delete both."): `LanguagePort::{relations, supports}` and their answer types go.
- Data flow: `impl Default for Elements`, `impl<Class, Word> Default for RetainedKeyIndex<Class, Word>`, `impl Default
  for
  ShapeIndex` (build 139 derives them) and `Trees::lossless(&mut TableBuilder, Offset) -> Lossless` on `TreesService`.

## 2. Success criteria

| ID | Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|---|
| S1 | Compiles clean | `cargo check --all-targets --all-features` | 0 errors, 0 warnings | Builder (item 9) | in the worktree, against the stubs |
| S2 | Normalized declarations match api.txt; downstream callers compile | `cargo public-api -sss` through `checks/listing-diff.py` | prints nothing; local author probe and downstream production libraries compile | Builder (item 9) | in the worktree |
| S3 | Every tests.tsv test passes | `cargo test -p idiomatic-sh-ryo-language` | the 104 rows of tests.tsv, bdd and compile_fail included; none ignored; stub failures listed as STUB-GAP at the Builder step | Builder; Integrator for the full run | worktree; bead .26 |
| S4 | Checklist A-N | section 4 | every line PASS or `n/a` with its reason | Builder and Integrator per row | before done |
| S5 | Findings identical to build 139 | `price-line-run.py` on fastapi, dagster, hono, ripgrep, root; the twelve workloads (`short-check.sh`) | findings equal build 139's on all five or it stops; identical on all twelve | Integrator, gate | after the layer joins |
| S6 | Instructions in this crate (G1) | Callgrind exclusive Ir of `ryo_language`, `price-root-split.py` with `PRICE_BY_CRATE=1` | no more than +0.2% individually at >=1% reference Ir share; always count in total on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md REQ-NOCOPY-01) | Integrator | after G1 step 1 |
| S7 | Program total instructions (G1) | the same traces, total Ir | no more than +0.2% on the same five (gate-nocopy.md REQ-NOCOPY-01) | Integrator, gate | as above |
| S8 | Allocator calls (G3) | `price-malloc-calls.py` | MALLOC delta no more than +0.5% on each of the five (gate-nocopy.md REQ-NOCOPY-03) | Integrator | as above |
| S9 | Test-only and real-tool symbols (G4, G5) | `nm --defined-only` over tm, vec, vec_ts, vec_rust, ryo | zero matches for the complete G4/G5 signature sets in every readable nonempty symbol table; metered controls positive; plain stderr has zero METER records (gate-nocopy.md REQ-NOCOPY-04, -05) | Integrator | images built |
| S10 | Bar cells CPU, one worker, Python | window-nine | `median(new) <= median(b139) x (1 + NF)`; dagster 18.167 CPU-s NF 0.75%; Django 8.195 NF 1.30%; pandas 10.260 NF 1.85%; fastapi 1.990 NF 1.67% (gate-outcome.md, the bar table) | Integrator (cold window), gate | quiet window |
| S11 | Bar cells CPU, one worker, TypeScript and Rust | window-nine | as above; hono 0.749 CPU-s NF 1.55% (gate-outcome.md, the bar table); vite 1.327 NF 0.49%; ripgrep 0.394 NF 1.64%; clap 0.462 NF 2.34% | Integrator, gate | quiet window |
| S12 | Bar cells wall and peak (Python, TypeScript, Rust) | window-nine cold | every wall, cpu and peak cell at or below b139's median x (1 + that cell's NF from nf139) | Integrator | quiet window |
| S13 | Bar cells Tastemaker | window-nine | floor only: check CPU 21.476 CPU-s NF 1.11% (gate-outcome.md, the bar table) | gate | quiet window |
| S14 | Bar cells warm rerun and one edit (decision 12.6) | `window-warm.py`, three repetitions | no worse than build 139 re-measured in the same window beyond NF: Django nf139 85.8 ms NF 6.67%, 2,313.2 ms NF 6.05% (gate-outcome.md, the bar table); the same for pandas, fastapi, dagster, hono, vite, ripgrep, clap, check | Integrator | quiet window |
| S15 | The fill share of CPU | the CPU cells above | 13% today (plan 10.4), no worse; rides in the CPU cells | Integrator | with the cells |
| S16 | Per-step seams' landing gate | Callgrind with `InstrumentsOff` | `language.walk`, `.consume`, `.token_words`, `.notes` (per file; also hono and ripgrep for the typescript and rust walks); `language.fill.<relation>`; `language.named`; `language.project.file_rows`, `.file_entries`: each +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | Integrator | with G1 |
| D2 | dagster/noqa_ranges_cpu, one worker | PG56 2.651 to 0.680 CPU-s | identical suppression rows; same-window NF on the disjoint suppression subtotal | Integrator | paired passes |
| D2 replay | idiomatic-arch-digest-not-stamp-alone and idiomatic-arch-no-env-reads | pinned replay inputs of gate-outcome.md §8.4 | byte-equal receipts, manifest identities, unknowns and refusals per pass; CPU within own floor | Integrator | paired passes |
| S17 | Expected improvements | none of its own (gate-outcome.md) | - | - | - |
| S18 | Bar-cell rule | every cell | no cell worse than build 139 beyond that cell's measured noise floor, build 139 re-measured in the same window, medians of three passes, NF from nf139; an expected improvement that does not show is OWED (gate-outcome.md "The rule") | gate | quiet window |

Shared vocabulary (FileVisit, FactSource, Fillers, WalkEngine and numbered file types) lives in domain/connection.
The inbound walk imports that vocabulary and defines NumberedWalk and its WalkEngine implementation in walk/numbered/value.rs.
The numbered.rs module contains declarations only. The crate root re-exports NumberedWalk.
The link factory passes walk and instruments to its fallible constructor.

The growth case owns distinct whole and keyed column sinks. Clear both for each comparison in the same visit.
collect_file clears once, projects tree relations, runs each real fill, keeps partials and propagates refusals.
The route cases own their private column sinks. In sorted traversal, finish the syntax digest and canonical IDs
before clearing and reborrowing the collector for semantic rows. Recorder and verifier use identical digest boundaries.
Project supplies ProjectFileRows to the erased per-file entry. Its generic provider writes directly into the concrete
sink. On success drain_into forwards typed rows in emission order and preserves relation, file, cause and missing kind
for partial reports. Discard the sink on failure. SourcePath and inventory FilePath lend their spelling through AsRef.
ProjectAnswer.consulted carries the original ProjectDependency for each read: its path and the digest of the bytes
actually used or Missing. ObservedEntries::as_slice lends the ordered observations.
Capture entry kinds separately. Preserve the fork digest bytes through the opaque DependencyFingerprint.
Convert its 16 bytes with u128::from_le_bytes and recover them with to_le_bytes for publication and replay.
Bytes::as_slice lends a ByteSlice from the owned buffer. The paired Vec conversions transfer ownership.

Local tests compare emitted rows, relation identity and manifest results against private sample data.

Private walk and project tests allocate their own column sinks.
Nested reads clear and reborrow it, checking rows through read/read_named. The project_rows helper runs resolution and
manifest readers even for an empty file list. The named corpus recorder writes the verifier’s sorted traversal.

The link macro's registration arm calls LanguageRegistration::register(name, build, numbered, project).
Return the registrar's associated Registered value. The ordinary link uses a registrar that builds LanguageConnection.
The execution registrar keeps the same provider with its file consumer and erases the composed whole-file entry.
Its worker opens open_typed once. TypedReader::visit forwards the numbered file to NumberedConsumer::consume
with a sized FactSource over the real Fillers state. The erased fixture reader delegates to the same worker visit.
Enter one render extent per operator step. Pull each reached input, render through the concrete source, intern
the file spelling in the same worker dictionary and emit immediately. Skip NotApplicable; stop at the first
Unsupported, provider error or sink refusal, retaining previous assignments. Allocate no request or result vector.

File fills use the lent fact dictionary. NumberedWalk interns the empty spelling, then the checked fixed names in
order and freezes the base. Each worker opens independent fact and named layers and clears both before a visit.
Bind the needed symbol suffix after filling the columns. For C columns count C takes and C submissions.
Construct text kinds from the walk’s spells. TokenLinks enumerates the provider’s actual ordered links.
Supply current reader presence and token-order availability. A reader override wins before native schema selection.
Use one NamedRequest over the surviving schemas in name order, with file.named_words and the lent Symbols.
Validate reply length before adopting any sink. Refuse every schema on mismatch with
`provider returned the wrong number of named tables`. Keep a named partial message by schema in this file.
Ordinary catalog and project partials retain typed Missing evidence.
Supply the vocabulary width to FileTreeWriter. Preserve no-fill on invalid coordinates. Decode embedded logical text
including WholeHost.
A generic traversal helper may use a recording writer. Complete walks classify fields and finish on the real writer.
Keep the 41 optional capability mappings and the separate baseline answer. Number fixed terms in DeclarationKind
iteration order with IntoEnumIterator in scope. Use the shared catalog membership bound on generic relation items.

The caller lends FileProject per visit. Keep scalar entry for single paths; entries observes an ordered batch
through the concrete bridge once per project phase. Section 5 keeps cross-file lookup reuse behind that bridge. The
Python one-worker CPU cell must improve beyond noise with identical membership rows. The gate
records remaining fastapi observe_entry instructions against 693.3 M. Cross-file dotted-path reuse remains open.
Section 7 uses whole general-relation fills. The I001 rewrite belongs to benchmarks; its fastapi one-worker target
is 0.22 s with 587 identical findings and 413 M Ir after subtracting F631 (control 1,354 M). A narrower import
relation or an extra language fill path has no agreed design.

The private allocation test runs its local reference parser on the same path and bytes. The test owns
its no-output writer and parser callback. Prepare storage before the measured window. Inside the window parse
the complete sample, record syntax acceptance, traverse implied nodes and diagnostics, visit each embedded
annotation once for either mapping, then box and drop the retained parse. The discard path keeps the position
stable and deposits no elements, names or diagnostic rows. Compare walked and parser blocks per sample.
Run the cases serially in an isolated executable with dhat as its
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
         idiomatic-sh-ryo-operators, idiomatic-sh-ryo-measure, thiserror, hashbrown, rustc-hash
      [dev-dependencies] sha2 =0.10.9, dhat =0.3.3, cargo_metadata, cucumber, tokio, trybuild, divan,
      idiomatic-sh-ryo-relations-test (the `rows_cases!` call; not in IMPORTS)
      [[test]] name = "bdd", harness = false; [[bench]] name = "performance", harness = false
      No outbound crate (no store), no SDK.
   The src tree (sheet 5t; every file named by its primitive):

   ```text
   idiomatic-sh-ryo-language/
   ├── Cargo.toml                                 # the manifest of this step: exact dependencies and zero features
   ├── LICENSE                                    # the crate's licence, as at build 139
   ├── README.md                                  # the crate's readme, as at build 139
   ├── benches/                                   # the crate's benches
   │   └── performance.rs                         # the divan bench: every measured method at N and 4N
   ├── tests/                                     # the integration tests
   │   ├── bdd.rs                                 # runs the walk and project acceptance features
   │   ├── compile_fail.rs                        # runs the ui cases
   │   ├── allocation.rs                          # `dhat::Alloc`: the fixture language's walk; a second fill no column
   │   ├── author.rs                              # local const identity and shape-key consumer
   │   ├── points.rs                              # the services enter every point over `PointLog`
   │   └── ui/                                    # *.rs + .stderr: 9 cases of this crate, the SDK's 11, decision 12.3's
   └── src/                                       # the crate's source
       ├── lib.rs                                 # pub mod inbound, outbound, domain; production re-exports
       ├── cases.rs                               # private test harness and its local selector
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
       │   └── fixtures.rs                        # private walk inputs and assertions
       ├── inbound/use_cases/project.rs           # the project use case's module file
       ├── inbound/use_cases/project/             # what a language with manifests implements
       │   ├── interface.rs                       # `ProjectUseCase`
              │   ├── service.rs                         # `reads_manifests`, `absent`, `reads!`, the `ProjectEngine` impls
       │   ├── use_case.rs                        # the project use case's own code
       │   ├── use_case_test.rs                   # its case table
       │   ├── acceptance.feature                 # the project feature
       │   ├── acceptance.rs                      # its runner
       │   ├── fixtures.rs                        # the project fixtures' module file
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
       │   ├── fixtures/fake.rs                   # private port mock with `connections()`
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

1a. BUILD THE CHECKS CRATE (spec.md 5.5)
   Path `crates/outbound/idiomatic-sh-ryo-language-test`, library `ryo_language_test`, `publish = false`, no Cargo
   features, `[dependencies]` exactly `idiomatic-sh-ryo-language` (the tree, table, relations, symbols and operators
   names come through its re-exports), no Ryo dev dependency. `src/lib.rs` exports one `pub fn` per row of the
   promises table in spec.md 5.5 (19 checks, named as that table names them, each generic over the engines of one
   `LanguageConnection`, with its inputs and expected answers built in the crate from the language's samples) and the
   macros `connection_cases!(<make>, <samples>)` (the first 13 checks), `file_project_cases!(<make>)` (the next four) and
   `language_registration_cases!(<make>)` (the last two), each expanding to one `#[test]` per check, each evaluating
   `<make>` itself. It
   exports no fake, mock, recorder or helper. It checks only what the trait lines promise: a language's own rows,
   kinds and reasons stay in that language's tests. This crate implements no `WalkUseCase` or `ProjectUseCase`, so it
   has no `tests/contract.rs`. Its rows are in tests.tsv with destination `src/lib.rs` of the checks crate.

   Each author-library concept: `interface.rs` named for its directory (`Builders`, `Decoded`, `ElementReads`, ..) whose
   methods are build 139's public functions, same names, `&self` first, on a unit `<Dir>Service` made by `Default`.
2. MOVE THE CODE (moves.tsv, 203 rows)
   Counts by kind: 88 rewritten + 17 path-only + 55 signature + 30 left-behind + 13 restored-main = 203. Every build 139
   file
   of crates/ryo/crates/language, core/src/outbound/language, sdk/src/resources/languages and sdk/src/domain/language
   has a row.
   Revisions: L = 2a207464c:crates/ryo/crates/language (build 139), K = core/src/outbound/language, S = sdk/src at
   2a207464c,
   M = f4ae3bd802 (main). Destinations are under src/ unless shown.

   | Destination | Source -> kind | What changes |
   |---|---|---|
   | Cargo.toml, LICENSE, README.md, src/cases.rs | L manifest rewritten; LICENSE, cases.rs path-only; README rewritten | item 1's manifest; the README names the two use cases, `LanguagePort`, `link!` and the kit |
   | lib.rs | L/src/lib.rs rewritten; S/resources/languages.rs rewritten | module lines, the exported macros, the re-exports (decision 12.8) |
   | inbound.rs, inbound/use_cases.rs | path-only; signature | `pub mod walk; pub mod project;` (parse goes) |
   | inbound/use_cases/walk.rs, walk/interface.rs, domain/connection/types.rs, domain/connection/errors.rs | walk interface signature; walk vocabulary and fillers/types.rs:34-194 to domain/connection/types.rs; walk error to domain/connection/errors.rs | `WalkUseCase: Fillers` keeps its 10 methods with no default body, walking into `ryo_tree::FileTreeWriter`; `WalkRequest` gains `notes`, `fields`, `naming: LanguageNaming`; `FillItem::fill(file, words, rows)` as build 139 (no demand, 12.12), rows through `&mut impl Rows<Row>`; `KeyedFillItem::KEYS` lists the columns the item has a key body for (12.3); one `WalkError { Unsupported, Library }` with build 139's texts; coverage answers `Coverage`; no Option |
   | inbound/use_cases/walk/service.rs | L/src/domain/fillers/types.rs:195-419 rewritten; S/resources/languages/macros/fills.rs rewritten | the fill macros and `fills!`, which writes `KEYS` from its key clauses, its arms as build 139 (`\|file, words, rows\|`; each key clause checked against `RelationsItem::KEYS` by a const assertion) |
   | inbound/use_cases/walk/use_case.rs, use_case_test.rs, fixtures.rs, acceptance.* | rewritten / signature / path-only (8 scenarios); L parse/acceptance.{feature,rs} rewritten | walks into the caller's `FileTreeWriter`, no tree owned by the language; tests restated on the tree, the run's `Dictionary` and a `TableFill` double; parse's 2 scenarios restated on the walk |
   | tests/support/rows/ | L parse test data | private row expectations and failure comparisons |
   | inbound/use_cases/project.rs and its files | L project files: use_case, use_case_test and fixture contract rewritten (empty file_entries, Unsupported file_rows, private case sink); interface, types and service adapted (S macros reads.rs, statements.rs) | `ProjectUseCase` with no default body; `file_rows(.., &mut impl RowWriter)` (decision 12.6); `absence_of -> Option` becomes `coverage -> Coverage`; `reads!` (manifests arm) and its statements in project/service.rs |
   | domain/connection/types.rs, inbound/use_cases/project/service.rs | L/src/domain/answers/types.rs:18-31 signature, :151-183 path-only; L/src/domain/answers/service.rs:1-11 signature | `declared::Manifest` (the seal of `ManifestItem`), `Support<R>` and its private `Answer<R>`, `absent<T>(AbsenceCause) -> Support<T>` |
   | domain.rs, domain/connection.rs, connection/interface.rs | 3 new | concept mod lines; `Connection { file_source, fixed, syntax_error_rows, filled, filled_keyed }` public (12.16) |
   | domain/connection/service.rs | L/src/domain/fillers/service.rs:1-99 rewritten; L/src/domain/facts/service.rs:317-341 signature, :96-118 rewritten, :29-35 path-only; S macros catalog.rs, constants.rs rewritten | `file_source(file, &I)` (its `FileSource<W, I>` enters `language.fill.<relation>`), `filled` (with `&Demand`; every column of every row, one column per catalog column in order, at most once per relation per file, 12.12); `filled_keyed` (a key body only for a column of the item's `KEYS`, 12.3); `syntax_error_rows`; `fixed` is the fixed name's place + 1 in the file's own words (M13); `place_word`; `catalog_names`, `language_crate_version!` |
   | domain/connection/types.rs | L parse/named.rs rewritten; L/src/domain/facts/types.rs:1-175, 290-377 rewritten | `NumberedReader::visit` (`WalkRequest`, `WalkError`, `&mut ryo_tree::FileTree`, `&dyn FileProject`); `FileFacts`, `ProjectFacts`, `FactSource::fill(relation, &Demand, &mut Dictionary, &mut dyn TableFill)` |
   | domain/connection/service_test.rs, fixtures.rs, fixtures/growth.rs | L facts/service_test.rs rewritten; L fillers/service_test.rs, fixtures.rs, fixtures/growth.rs signature | restated on `Demand` and a `TableFill` double; clear case-local whole and keyed column sinks and compare filtered borrowed rows within one visit |
   | tests/support/rows/local_cases.rs | S/resources/languages/contract.rs | private checks of the numbered adapter |
   | domain/connection/language_connection/value.rs, value_test.rs | K/adapters/use_case/connection.rs, S/domain/language/types.rs:30-175, S macros link.rs rewritten; one new | `LanguageConnection` (private fields, Clone, two engines: walk and project), made by `LanguageConnection::new` and `link!(name, walk: .., project: .., instruments: ..)`, which answers `Result<LanguageConnection, FixedNamesError>` (the walk wrapped once in `NumberedWalk`, 12.13) |
   | domain/connection/languages/value.rs, value_test.rs | S/domain/language/types.rs:176-219 rewritten; one new | `Languages(pub Vec<LanguageConnection>)`, the plain list a user writes, with `reads` and `skipped` |
   | inbound/use_cases/walk/numbered.rs, numbered/value.rs, numbered/value_test.rs | L walk/numbered.rs:1-336 rewritten; L/src/domain/facts/service.rs:36-77 rewritten; L walk/numbered.rs:337-356 to numbered/value_test.rs, signature | `NumberedWalk<W, I>`: the one adapter from a walk to the numbered visit (row 5); `new` answers `Result<Self, FixedNamesError>` (12.13); the base of fixed names built as build 139's `base_words` (facts/service.rs:36-77, L18); the reader's own words of each file, cleared per file and lent as `fact_words` (M13); any walk error answered `Unsupported` (12.14) |
   | outbound.rs, outbound/language.rs, interface.rs, types.rs, errors.rs | one new; K files signature | `LanguagePort` moved from core: `walks()` becomes `connections()`, no default body, no `impl for Arc<L>`; `ProjectAnswer`, `ProjectToRead`, `ManifestReading`, `UnknownReasons`, `LinkedNames`; `LanguageError` reasons are `ToolMessage` |
   | outbound/language/factory.rs, adapters.rs, adapters/linked.rs, linked/adapter.rs, constants.rs, adapter_test.rs | K factory.rs, adapter.rs rewritten; adapters.rs, use_case.rs signature; constants.rs path-only; one new | `factory::linked(Languages, I) -> impl LanguagePort`; `LanguageLinkedAdapter` pub(crate), every linked language asked in order; the texts of its two refusals (`TWO_LANGUAGES_UNLISTED`, `OBSERVATION_RECEIPT_DIFFERS`), private; the port's contract over `linked` |
   | outbound/language/adapters/linked/adapter_test.rs | K adapter tests | local engines and direct assertions |
   | domain/<14 author concepts> | `L/src/domain/<module>/**` rewritten (13), builder state types use table Position and tree ChildOrdinal; builder fixtures use BuildersService; flow_table, completion and kind_index use the owner types and receivers; module files signature | free functions become `impl <Concept> for <Concept>Service` methods, same names, `&self` first; `elements` -> `element_reads`, `expansions` -> `expansion_marks`, `symbols` -> `symbol_table` (renamed directories) |
   | domain/fixed_names/** | types.rs:1-37, errors.rs path-only; module file, types.rs:38-57, service_test.rs signature; service.rs rewritten | `CheckedNames<'n>` built by `TryFrom<&[NameText]>` (was the free `checked`) |
   | domain/kind_index/** | L kind_index/{service,service_test,fixtures}.rs signature; relations' kinds/service.rs rewritten, service_test.rs signature | `kinds!` beside `index_kinds`; its 4 case rows |
   | domain/{completion,diagnostics,flow_table,reasons,words}/** | completion and flow_table receivers and imports rewritten; reasons/types.rs signature, diagnostics and words per moves.tsv | preserve each private algorithm |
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
   The built crate's generated listing must equal it.

   | Group | Listed declarations | Items |
   |---|---|---|
   | USE CASES | 668 | `WalkUseCase` and `ProjectUseCase` by their full paths and every type they reach; `Fillers`, `FillItem`, `KeyedFillItem`, `FactSource`, `NumberedReader`, `WalkEngine`, `ProjectEngine`; the author library (14 interfaces and services, made by `Default`); the macros; the re-exports (decision 12.8) |
   | PORTS | 38 | LanguagePort with its request and answer types; adapter production methods. |
   | FACTORIES (not a contract) | 88 | `outbound::language::factory::linked`; `LanguageConnection::new`; `NumberedWalk::new` (answers `Result<Self, FixedNamesError>`); `LinkedProject::new`; the services' `Default` impls; `CheckedNames::try_from` |

   No `impl LanguagePort for Arc<L>`; no Option in a public line; no `NodeTable`, `NodeTableBuilder`, `FilledColumns`,
   `FactColumn`, `Wanted`, `FileWords`, `FixedIds` anywhere public; no `pub fn` outside an impl but `absent`,
   `reads_manifests` and `outbound::language::factory::linked`. The connection calls are
   `Connection` methods on `ConnectionService`, a connection is made by `LanguageConnection::new`, checked names by
   `CheckedNames::try_from`.
   `LanguagePoint` is crate-private. The fixture checks stable names through its injected instruments.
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
   c) No config flags. Zero Cargo features; no environment read; no mode or boolean argument that
   picks an
   algorithm (V14: every bool is a named type: `Expansions`, `LanguageNaming`, `ProjectUse`, `FillCompleteness`,
   `TextCarriage`);
   no `cfg` switch.

   | Build 139 flag in this code | Replaced by |
   |---|---|
   | F11: the kit's `RYO_ROUTES_RECORD`, `RYO_ROUTES_CORPUS`, `RYO_ROUTES_CORPUS_NAME` env reads | Frozen cases only verify. The snapshot binary privately records the same sorted inputs with an explicit reason. |
   | `RYO_X_FILLS` (the SPIKE fill counters) | left behind (moves row fillers/service.rs:100-261) |
   | `WalkRequest.explicit: bool` and the other bools | named types (`LanguageNaming`, ..) set from data |

   Swappable parts taken instead: whole languages, through `WalkEngine` and `ProjectEngine` in `LanguageConnection::new`
   and
   `Languages` in `factory::linked`.
5. WRITE THE TESTS (tests.tsv, 124 rows)
   Exercise the local adapter and writer directly through their production interfaces.
   Compile the private test language and PointLog into the local integration targets and bench.
   Exercise file_source_forwards_render_outcomes with local fillers and the file dictionary.
   Call the local filler writer in filler_writer_preserves_columns_and_partials. Read the deposited column in place;
   assert owned_cell and owned_at both zero, with C take and C column calls.
   Store the fixed conformance counts oracle at tests/fixtures/profile/counts.json, keyed by point with calls,
   rows_in, rows_out and outcome.<name> counts. The recording test asserts the full point set including every
   declared fill and projection and each expected value against that oracle. The crate-local point driver uses the same
   fixture, including successful and failed walks and written and absent fills. Each tool receives the same requests.
   Counts: 59 restated, 23 carried, 23 new = 105 in this crate, and 19 new in the checks crate (spec.md 5.5, step 1a);
   the first 13 run through each language's `connection_cases!` call, the next four through inbound/lint's
   `file_project_cases!` calls, the last two through edges/sdk's `language_registration_cases!` call. This crate runs
   `ryo_relations_test::rows_cases!` once, on `ColumnsWriter` (dev-dependency `idiomatic-sh-ryo-relations-test`, not
   on the `IMPORTS:` line).
   In the names service tests use two local collision inputs. Resolve hash 7 at two logged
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
   allocation and steady-state checks, linked-adapter behavior and instrument counts. Each test is grouped by file:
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
   File `tests/support/rows/reading_test.rs` (carried, 1): rows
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
   The linked adapter test checks connection order, lookup, observations and refusals with local engines.
   File `src/outbound/language/adapters/linked/adapter_test.rs` (new, 4): the contract over linked(Languages) of the
   fixture languages; each language reads only its own notes; the port's two refusals (REQ-LANGUAGE-8)
      `succeeds`, `each_language_reads_only_its_own_notes`,
      `the_port_refuses_two_languages_that_name_different_unlisted_manifests`,
      `the_port_refuses_a_changed_observation_receipt`
   File `src/outbound/language/fixtures/fake.rs` (restated, 1): local mock inputs for direct linked-adapter assertions
      `fake LanguagePort (fixture)`
   File `src/domain/connection/language_connection/value_test.rs` (new, 1): LanguageConnection::clone shares its engines
      `a_connection_clones_and_answers_both_engines`
   File `src/domain/connection/languages/value_test.rs` (new, 1): Languages::reads and skipped over two fixture
   languages
      `reads_and_skipped_over_linked_languages`
   Private tests compare frozen rows and whole/keyed fills from the numbered adapter using local engines.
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
   File `tests/support/rows/frozen.rs` (restated, 3): the frozen samples are the routes samples
   (restated w...
      `the_frozen_samples_are_the_routes_samples`, `the_tag_a_failure_names_exists`,
      `a_failure_names_the_tag_and_the_first_differing_line`
   File `tests/support/rows/routes.rs` (restated, 4): each declared spelling needs a positive sample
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
   File `tests/points.rs` (new, 1): the crate's services over `PointLog` (`PointLog::default()`) run
   the cra...
      `language_enters_every_point`

6. PROFILE (locked spec: spec.md section 9; read by checks/profiling.py)
   Product composition passes `InstrumentsOff`. Crate tests supply local instruments. The probe uses PointLog.
   TAKES INSTRUMENTS: `factory::linked`, `NumberedWalk::new`, `LinkedProject::new` (api.txt FACTORIES; `link!` hands the
      adapter to the last two)   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or
      `E::Instruments` of its environment; the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the
      product and gate images); the per-file call `Connection::file_source(file, &I)` takes the kit the walk holds, and
      the neutral fixture enters `language.walk.{syntax,tree,model,recognize,finished}` and
      `language.project.{context,manifest,spread}` through that kit. Each real provider uses its own prefix (P3.20).
   POINTS: `language.vocabulary` (`Vocabulary`); `language.open` (`Open`); `language.walk` (`Walk`) (per step);
      `language.walk.syntax` (`WalkSyntax`); `language.walk.tree` (`WalkTree`); `language.walk.model` (`WalkModel`);
      `language.walk.recognize` (`WalkRecognize`); `language.consume` (`Consume`) (per step); `language.token_words`
      (`TokenWords`) (per step); `language.notes` (`Notes`) (per step); `language.fill.<relation>` (`Fill`) (per step);
      `language.named` (`Named`) (per step); `language.projection.<relation>`
      (`Projection`) (entered by the private projection driver through the caller's kit); `language.project` (`Project`);
      `language.project_entries` (`ProjectEntries`);
      `language.project.resolve` (`ProjectResolve`); `language.project.file_rows` (`ProjectFileRows`) (per step);
      `language.project.file_entries` (`ProjectFileEntries`) (per step); `language.project.context` (`ProjectContext`);
      `language.project.manifest` (`ProjectManifest`); `language.project.spread` (`ProjectSpread`);
      `language.open.layer` (`OpenLayer`); `language.walk.clear` (`WalkClear`); `language.vocabulary.freeze`
      (`VocabularyFreeze`); `language.walk.writer` (`WalkWriter`);
      `language.walk.finished` (`WalkFinished`)
   OUTCOMES: use walked, library, unsupported, written and absent literals from constants.rs.
      Count each answer at its point through `Instruments::outcome`:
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
   BENCH: register benches/performance.rs as performance (divan, harness = false, private support). For each case use N
      and 4N, the test-local no-op instruments, identical fixture inputs and the three per-element and growth measures.
      On the fixture walk invoke capabilities(), configuration_identity(), includes_expansions(relation),
      named_declarations(), recognizes(path,naming), skips(), source_words(), unknown_reasons(), uses_project(),
      walk(request,needs,writer,scratch,visit). Exercise open and visit through the numbered wrapper.
      Invoke each declared fill, one surviving named batch and a concrete render step on the visited file.
      On the fixture project invoke manifests(), primary_role(path), project_entries(request,entries), resolve(request),
      file_entries(request,file,bytes,entries), file_rows(request,file,bytes,observed,symbols,writer) and each manifest
      reader. Require a nonempty file entry case that enters language.project.file_entries.
      On factory::linked with the fixture registry invoke connections(), kind_vocabularies(), linked(),
      project(request,symbols,writer), project_entries(request), reads_manifest(path) and unknown_reasons().
      Give each method its own registered case and record ns-per-element, ns-per-element-4n and growth-percent.
      In performance, replay the success fixture from the corresponding service_test for each method below.
      Construct the same public service and operands as that fixture, timing only the named invocation at each size.
      Connection fixture calls fixed, syntax_error_rows, filled, filled_keyed, file_source.
      Builders fixture calls decoded_token, diagnose, enter_node, leave_node, node_property, node_property_fmt,
         table_builder, token.
      Decoded fixture calls binary64_text, decoded_at, exact_digits, property_at.
      ElementReads fixture calls children, diagnostic_count, diagnostics, end_at, end_of, first_token_text,
         flags_at, kind_at, last_at, ordinal_at, parent_at, positions, start_at, text_at.
      ExpansionMarks fixture calls adopt, mark_expansion, release.
      Files fixture calls primary_role_from_manifests.
      Flow fixture calls flow_edge_word, flow_step_word.
      Keys fixture calls clear_keys, intern_key, push_key_word.
      Names fixture calls begin_name, derived_of, end_name, name_count, places_of, push_name, push_span,
         push_text.
      Notes fixture calls has_noted_words, note_of, note_word, set_note.
      ProjectContext fixture calls entries, receipt, state.
      Shapes fixture calls child_class, clear_shapes, prepare_shapes, push_shape_word, shape_class_at.
      SymbolTable fixture calls clear_symbols, intern_derived, place_of, text_of, vocabulary_symbol.
      Targets fixture calls reach_of, resolve_target.
      Trees fixture calls fill_to, lossless_decoded_token, lossless_enter, lossless_leave, lossless_token,
         readable_text, lossless.
   LANDING GATE:
      `language.walk`, `language.consume`, `language.token_words`, `language.notes` (per file): +0.2% instructions or
         less against build 139 on fastapi and dagster, with InstrumentsOff (and on hono and ripgrep for the typescript
         and rust walks).
      `language.fill.<relation>` (per relation per file): +0.2% instructions or less against build 139 on fastapi and
         dagster, with InstrumentsOff; the fill share of CPU (13% today) no worse.
      `language.named` (per surviving named batch): +0.2%
         instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      `language.project.file_rows`, `language.project.file_entries` (per project file): +0.2% instructions or less
         against build 139 on fastapi and dagster, with InstrumentsOff.
   MAY IMPORT: table, tree, symbols, relations, operators, measure; dev: external test dependencies only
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
   | 12 fill on first use | `fill` per relation when a step first reads it, at most once per relation per file; `fills_are_complete` kept | `NumberedFile<F>.facts: &mut F` lent for the visit |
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
   | findings on the five | I6 candidate and reference trace pairs for all five workloads | Integrator |
   | G1 | the `PRICE_BY_CRATE=1` loop of item 9 over the five | Integrator |
   | G3 | the `price-malloc-calls.py` loop of item 9 | Integrator |
   | G4, G5 | benchmarks I9 over tm, vec, vec_ts, vec_rust, ryo | Integrator |
   | CPU, wall, peak cells (Python, TypeScript, Rust) | I10 fresh paired windows and per-cell nf139 floors | Integrator |
   | warm and one-edit cells | I11 warm and edit medians on eight ordinary workloads | Integrator |
   | landing-gate lines | the G1 traces with `InstrumentsOff`, fastapi and dagster (and hono, ripgrep for the walks) | Integrator |
   | allocation | `cargo test -p idiomatic-sh-ryo-language --test allocation -- --test-threads=1`, alone in its process | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | benches/performance.rs (divan): `walk/visit`, `fill/<relation>`, `render`, `project/resolve`, `project/file_entries`, `project/file_rows`, `port/{connections, kind_vocabularies, linked, project, project_entries, reads_manifest, unknown_reasons}` | each public use case and port method alone is no slower and grows no worse than linearly; held by the `performance/language` Asymptote lock | `cargo bench -p idiomatic-sh-ryo-language --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent | Builder compiles it; Integrator runs it |
   | the crate's profile | every per-crate measure reports `ryo_language` | I13 and I14 capture and join build, bench, workload, zero-file and point evidence | no `MISSING` line | Integrator |
   | allocation test (`tests/allocation.rs`, `dhat::Alloc`) | a walk allocates as the parser library does; a second file's fill allocates no column | `cargo test -p idiomatic-sh-ryo-language --test allocation -- --test-threads=1` | passes, alone in its process | Integrator |
   | numbered adapter | walks local samples, fills whole and keyed rows | `cargo test -p idiomatic-sh-ryo-language` | assertions pass | Builder |
   | price lines by crate (Callgrind) | exclusive Ir of `ryo_language` and allocator calls | the `PRICE_BY_CRATE=1` and `price-malloc-calls.py` loops of item 9 | within +0.2% and +0.5% on each | Integrator |
   | lint images `vec`, `vec_ts`, `vec_rust`, `tm` | the measure of rows 3 to 44; they reach this crate through the SDK | built by the gate's images.sh | build unchanged | Integrator, gate |
   | twelve-workload findings | the engine gives build 139's findings | I6 short-check against verified images | every step PASS | Integrator after the layer, gate |
   | Ruff, Oxlint, Clippy parity | every fill a rule reads answers as before | the three-scores invocation in builds/27-gate.txt (benchmarks/brief.md DONE WHEN) | prints SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | gate |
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
| A1 | api.txt has exactly USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt headings USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | Builder |
| A2 | each use case one trait named like its directory; nothing else public but reachable types | `WalkUseCase`, `ProjectUseCase` by full path (api.txt USE CASES); the author library and re-exports public by decision 12.8 | Builder |
| A3 | each port declared by the crate that uses it | `LanguagePort` declared here (api.txt PORTS), used by project, lint and validate | Builder |
| A4 | everything an implementer needs for a port is public | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| A5 | everything else private, with a reason under NO LONGER PUBLIC | api.txt NO LONGER PUBLIC: each private item with its reason | Builder |
| A6 | one factory per adapter; only edges call factories | one adapter, one factory: `factory::linked`; only edges call it | Builder |
| A7 | built public API equals api.txt line for line | item 9 BUILDER: `cargo public-api ... -sss` through `checks/listing-diff.py ryo_language` prints nothing | Builder |
| B1 | no `Option` public anywhere | `python3 C/checks/check-plain.py C` prints nothing for outbound/language | Builder |
| B2 | no bare primitives in public signatures or fields | `python3 C/checks/check-plain.py C` prints nothing for outbound/language | Builder |
| B3 | one definition per concept; every type in exactly one listing | `python3 C/checks/check-types.py C` prints nothing for outbound/language | Builder |
| B4 | every enum lists its variants, every struct its fields | `python3 C/checks/stub-workspace.py C <out>` then `RUSTFLAGS=-Dwarnings cargo check --all-targets`: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| B5 | no layout word in a signature | no `NodeTable`, `FilledColumns`, `FactColumn` in a signature (api.txt:16; sheet section 9) | Builder |
| C1 | long-lived dependencies injected once, through `new` | engines into `LanguageConnection::new`, the adapter into the three constructors, `Languages` into `linked` (item 4) | Builder |
| C2 | no use-case or port method takes or returns the worker's store | `python3 C/checks/check-di.py C` prints nothing for outbound/language | Builder |
| C3 | methods take only what they act on, plus lent dictionary and writers | `visit` takes the request, the tree and the lent words only | Builder |
| C4 | injected types generic; more than three dependencies means one environment trait | `NumberedWalk<W, I>`, `LinkedProject<P, I>` generic; no environment trait needed (two dependencies) | Builder |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | linked worker dispatch once per file; concrete FactSource in the reached render loop (decision 15) | Builder |
| C6 | only edges name concrete implementations | `LanguageConnection::new` called by `link!` alone; no concrete language named here | Builder |
| C7 | a fixture can implement each use case and port in a few lines; a test drives the crate through fakes | tests `linked_adapter_reports_connections_and_refusals` over the local adapter, `succeeds` (adapter_test.rs) pass | Builder |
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
| H3 | Self-contained tests | Use local column, row and instrument implementations; check the six imports and their features. The checks crate (spec.md 5.5) depends on this crate only. | Builder |
| H4 | Minimal public surface | Check surface.md against source moves and api.txt. | Builder |
| I1 | no open choice; every DONE WHEN line starts with a command | `python3 C/checks/check-workorders.py C` prints nothing for outbound/language | Builder |
| I2 | moves.tsv covers every file of the concept, paths and ranges real | `python3 C/checks/coverage.py C` prints nothing for outbound/language | Builder |
| I3 | tests.tsv carries every old test or says why; contract tests for each port | tests.tsv 104 rows carried or restated with reasons; direct checks on the linked adapter with local engines | Builder |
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
| N1 | wall time P1 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N2 | CPU time P2 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N3 | phase clocks P3 under build 139's names | n/a: produces no phase clock (profiling.md section 3, P3 `n`) | - |
| N4 | start-up P4 | n/a: no start-up of its own (P4 `n`) | - |
| N5 | warm and one edit P5 | n/a: no warm or edit figure of its own (P5 `n`); the warm cells are held in item 9 | - |
| N6 | CPU samples P6 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N7 | off-CPU P7 at every point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N8 | call time P8 at every point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N9 | latency distribution P9 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers (P11 `n`) | - |
| N11 | start-up by crate P12 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N12 | instructions P13; +0.2% G1; `PRICE_BY_CRATE=1` in the brief | item 9 INTEGRATOR: the `PRICE_BY_CRATE=1` loop exits 0 with total and each non-std crate at >=1% reference Ir share within +0.2% on all five | Integrator |
| N13 | inclusive instructions and calls P14 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N14 | simulated cache misses P15 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N15 | branch mispredictions P16 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N16 | hardware counters P17 (or `unsupported`) | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N17 | peak RSS P18 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N18 | peak heap P19; G2 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N19 | heap at peak by crate P20 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N20 | allocator calls P21; G3 +0.5% | item 9 INTEGRATOR: the `price-malloc-calls.py` loop exits 0 (G3); I14 verifies P21-alloc-calls against the original allocator profile for each workload | Integrator |
| N21 | allocated bytes P22 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N22 | allocations independent of N P23: an allocation test | tests.tsv `a_second_files_fill_allocates_no_column`: the per-file count constant at N and 4N files | Integrator |
| N23 | cell crossings P24: a crossing test | tests.tsv `a_fill_crosses_once_per_column`: C takes and C column submissions, zero owned_cell and owned_at, deposited values read through a borrowed cursor | Integrator |
| N24 | retained bytes P25 as a DONE WHEN line | n/a: keeps no answers past the run (P25 `n`) | - |
| N25 | page faults P26 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N26 | context switches P27 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N27 | CPU migrations P28 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N28 | system calls by crate P29 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N29 | file bytes by crate P30 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N30 | kept-store size P31 | n/a: keeps no records (P31 `n`) | - |
| N31 | session counters P32 keep build 139's names | n/a: feeds no session counter (P32 `n`) | - |
| N32 | node counters P33 | n/a: counts no node runs (P33 `n`) | - |
| N33 | rows in and out P34 at row-making points | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N34 | outcomes P35 counted at a point | OUTCOMES: `language.walk` walked / `WalkError::Library` / `Unsupported`; `language.fill.<relation>` `Fill::Written` / `Fill::Absent`; I14 matches every outcome and count to the independent fixture oracle | Integrator |
| N35 | growth P36: N and 4N | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N36 | micro-bench P37 over every public method | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N37 | per-rule compile and case times P38 | n/a: compiles no rules (P38 `n`) | - |
| N38 | binary size by crate P39 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N39 | compile time by crate P40 | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N40 | tool: clock rows per point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N41 | tool: allocations rows per point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N42 | tool: counts; tests.tsv has `<crate>_enters_every_point` | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N43 | tool: trace span per point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N44 | tool: instructions at the points | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N45 | tool: samples markers | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N46 | tool: heap row per point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N47 | tool: hardware row per point | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |
| N48 | run counters read only through the adapter; 0 under `InstrumentsOff` | n/a: reads none of build 139's run counters (sheet section 8) | - |
| N49 | every crossed constructor takes `I: Instruments`, generic | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N50 | typed points: `<Crate>Point` and its `From` | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N51 | no point inside a per-cell/row/element/token loop | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N52 | every part worth swapping injected through `new` | SWAPPABLE PARTS: whole languages through `WalkEngine`, `ProjectEngine`, `Languages` = spec.md section 9 | Builder |
| N53 | only edges pick the tools; no clock, counter or span in the crate | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N54 | zero cost off: G1, G4, G5 | item 9 INTEGRATOR: benchmarks I9 exits 0 after inspecting all five images; G1 loop within +0.2% | Integrator |
| N55 | each per-step point has its landing-gate line | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N56 | the PROFILE block with its labels and DONE WHEN | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name `measure` | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N58 | no withdrawn profiling design on the listing | `python3 C/checks/profiling.py static outbound/language` prints nothing | Builder |
| N59 | the crate appears in every per-crate measure | I13–I14: matching profile, exact keys, units and original artifacts | Integrator |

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
| B7 | every `_cases!` macro passes for every implementer named in spec.md 5.5 | see B7 below | exits 0 with each of the 13 `connection_cases!` checks run in each of the nine languages and `rows_cases!` on `ColumnsWriter`, none ignored |

Use a Bash shell with `set -eu` and `C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`.

```bash
# B1: the crate compiles with every warning as an error.
RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-language --all-targets --all-features --offline
# Exit 0 with zero warnings and errors.

# B2: compare normalized declarations. B1 and the downstream integration build check the rest.
# The author integration target consumes the real library and exercises the semantic obligations of its public items.
cargo test -p idiomatic-sh-ryo-language --test author
# Exit 0; external_author_contract passes (one test, zero ignored).
for lang in css go html json markdown python rust toml typescript; do
  RUSTFLAGS=-Dwarnings cargo check -p "idiomatic-sh-ryo-$lang" --lib --offline || exit 1
done
# At integration each production author library compiles, zero warnings or errors.
cargo public-api -p idiomatic-sh-ryo-language -sss > /tmp/ryo_language.api && python3 $C/checks/listing-diff.py ryo_language /tmp/ryo_language.api
# Exit 0 and empty diff.
if grep -E 'ryo_language::(contract|fixtures)(::|$)' /tmp/ryo_language.api; then exit 1; else test "$?" -eq 1; fi
# Exit 0 with zero test exports.
cargo metadata --offline --no-deps --format-version 1 > /tmp/ryo_language_metadata.json
# Exit 0 and write the workspace package metadata.
python3 -c 'import json; p=next(p for p in json.load(open("/tmp/ryo_language_metadata.json"))["packages"] if p["name"]=="idiomatic-sh-ryo-language"); assert not p["features"] and all("fixtures" not in d["features"] for d in p["dependencies"])'
# Exit 0 with zero package features or dependencies enabling fixture support.


# B3: the crate's tests pass.
cargo test -p idiomatic-sh-ryo-language --no-fail-fast
# All nonstub cases pass. List each stub-body panic by test and generated stub path.

# B4: clippy passes with warnings as errors.
cargo clippy -p idiomatic-sh-ryo-language --all-targets --all-features -- -D warnings
# Exit 0 with zero warnings.

# B5: no withdrawn per-file twin, layout or word name is left.
if git grep -n -E 'ParseUseCase|NumberedVisit|NumberedFacts|FileRelations|ParseEngine|NodeTable|FilledColumns|FileWords|FixedIds|Wanted::|RYO_ROUTES' -- crates/ryo/crates/outbound/idiomatic-sh-ryo-language; then exit 1; else test "$?" -eq 1 || exit 1; fi
# Empty output, no withdrawn name, and no git error.

# B6: the profiling contract holds in the sources.
python3 $C/checks/profiling.py static outbound/language
# Exit 0 and empty diagnostics.

# B7: the checks crate builds with its one dependency, and every language passes the checks.
grep -c idiomatic-sh-ryo crates/ryo/crates/outbound/idiomatic-sh-ryo-language-test/Cargo.toml
# Prints 2: the package name and its one dependency, idiomatic-sh-ryo-language.
for lang in css go html json markdown python rust toml typescript; do
  cargo test --offline -p "idiomatic-sh-ryo-$lang" --lib -- every_span_lies_inside_the_file an_empty_project_resolves_with_no_rows || exit 1
done
# Exit 0; the filter names two of the 13 checks, and the language's own run of connection_cases! lists all 13 (cargo test --list).
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the crate's tests pass | see I1 below | passes the 104 rows of tests.tsv, bdd and compile_fail included; none ignored |
| I2 | the allocation and crossing tests pass, alone in their process | see I2 below | passes, alone in its process |
| I3 | the crate depends only on its listed crates | see I3 below | prints itself, table, tree, symbols, relations, operators, measure only |
| I4 | no withdrawn per-file twin, layout or word name is left | see I4 below | prints nothing |
| I5 | Tastemaker passes on the crate | see I5 below | passes crate-language, nu-hex-language, the allowlist, no-default-trait-methods and the re-pointed entries with no new violation |
| I6 | findings equal build 139's on the five price workloads | see I6 below | prints findings equal to build 139's on all five or it stops |
| I7 | instructions in the crate within +0.2% of build 139 (G1) | see I7 below | exits 0: total and every non-std crate with >=1% reference Ir share within +0.2% on each |
| I8 | allocator calls within +0.5% of build 139 (G3) | see I8 below | exits 0: MALLOC delta no more than +0.5% on each (G3) |
| I9 | no test-only or real-tool symbol in the images (G4, G5) | see I9 below | exits 0 after inspecting all five images (G4, G5) |
| I10 | every bar-table cell holds against build 139 | see I10 below | prints every wall, cpu and peak cell of new at or below b139's median x (1 + that cell's NF from nf139) on Python, TypeScript and Rust |
| I11 | warm rerun and one edit no worse than build 139 | see I11 below | prints, over three repetitions with medians against build 139 re-measured in the same window, the warm and one-edit cells no worse beyond each cell's nf139 noise floor |
| I12 | the bench runs and prints its growth measures | see I12 below | exits 0 and prints ns-per-element, ns-per-element-4n and growth-percent for every method in BENCH |
| I13 | the crate's profile is written | see I13 below | exits 0 with four distinct capture roles and original artifacts |
| I14 | each applicable measure and point has its original evidence | see I14 below | exits 0 with every required tuple and positive workload samples |

Run benchmarks/brief.md I6–I11 with the quoted gate inputs and price windows of P3.40 and the per-image G4/G5/G6
symbol and stderr checks of P3.39, including root in all five-workload price loops.

Use the verified revision, image manifest and price tag from builds/26-integrate.txt. Compare the three paired
medians against the fresh nf139 self-window from builds/27-gate.txt; retain separate cold, warm and edit results.
For D2 require the one-worker dagster suppression output byte-for-byte and its disjoint CPU subtotal within the
paired reference floor. For both mention-reading replay inputs compare manifest identities, receipts, unknowns
and refusals on every pass, with CPU within each cell's own floor (gate-outcome.md §8.4).

Use a Bash shell with `set -eu` and `C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`.

```bash
# I1: the crate's tests pass.
cargo test -p idiomatic-sh-ryo-language
# Exit 0 with every tests.tsv case passing, none ignored.

# I2: the allocation and crossing tests pass, alone in their process.
cargo test -p idiomatic-sh-ryo-language --test allocation -- --test-threads=1
# Exit 0 with allocation and crossing assertions passing.

# I3: the crate depends only on its listed crates.
cargo tree -p idiomatic-sh-ryo-language --edges normal --depth 1 | grep 'idiomatic-sh-ryo'
# Only language and its six declared normal dependencies appear.

# I4: no withdrawn per-file twin, layout or word name is left.
if git grep -n -E 'ParseUseCase|NumberedVisit|NumberedFacts|FileRelations|ParseEngine|NodeTable|FilledColumns|FileWords|FixedIds|Wanted::' -- crates/ryo/crates; then exit 1; else test "$?" -eq 1 || exit 1; fi
# Empty output, no withdrawn name, and no git error.

# I5: Tastemaker passes on the crate.
tm check crates/ryo
# Exit 0 with zero new violations across the language entries.

# I6: in the verified .26 pricing shell, from the integration root, with the candidate config and packs exported.
cd /workspaces/ryo-build/integration
rev=$(git rev-parse HEAD)
artifacts="/workspaces/ryo-build/receipts/$rev"
images="$artifacts/images"
tag="${rev:0:9}"
P=/workspaces/ryo-poc-evidence/next/build/ports
C="$P/stage2/contracts"
S="$P/../one-engine/scripts"
G="$P/../tm-int/scripts"
source "$P/gate-paths.sh"
bash "$P/short-check.sh" "$PWD" --images "$images"
# Exit 0 and identity PASS on twelve workloads. In the verified .26 candidate shell:
PRICE_COMPARE_TAG="$tag" python3 "$S/price-line-run.py" "$rev" "$images" cg fastapi dagster hono ripgrep root
# Exit 0, five matched pairs of Callgrind traces with identical answers.
# I7: use the matched price receipts from I6 and the full G1 threshold on every workload.
for work in fastapi dagster hono ripgrep root; do
  report="$artifacts/$work-ir.txt"
  PRICE_BY_CRATE=1 MECH_PROJECT="$work" python3 "$S/price-root-split.py" "$tag" > "$report" || exit 1
  grep -Eq 'TOTAL.*[0-9]' "$report" && ! grep -qw OVER "$report" || exit 1
done
# Five nonempty totals; G1 total and every non-std crate >=1% of baseline within +0.2%.
# I8: use the same five measured pairs.
for work in fastapi dagster hono ripgrep root; do
  report="$artifacts/$work-malloc.txt"
  python3 "$S/price-malloc-calls.py" "$tag" "$work" > "$report" || exit 1
  grep -Eq 'MALLOC.*[0-9]' "$report" && ! grep -qw OVER "$report" || exit 1
done
# Five measured MALLOC comparisons within +0.5%, zero breaches.
# I9: in the .27 shell after I14's metered images and the separately staged release CLI.
python3 "$C/benchmarks/verify.py" symbols "$(cat "$artifacts/i14-dir")" "$artifacts/cli/release/ryo"
python3 "$C/benchmarks/verify.py" clocks "$(cat "$artifacts/i14-dir")" "$PWD"
# Exit 0; nonempty nm tables, full G4/G5 sets, clean plain stderr and exercised controls per metered image.
# I10: use the fresh complete candidate and reference self-window tags in the builds/27-gate.txt shell.
python3 -IB "$G/gate-compare.py" "$tag" "$floor"
# Exit 0 on three-pass medians under each fresh nf139 floor. Exit 2 requires a fresh paired window.
# I11: judge warm and edit from the complete window, independently from cold timing.
python3 -IB "$G/gate-compare.py" "$tag" "$floor"
# Exit 0, all eight ordinary warm and edit medians within their matched reference floors.
# I12: the bench runs and prints its growth measures.
cargo bench -p idiomatic-sh-ryo-language --bench performance -- --sample-count 3
# Exit 0 with N and 4N ns-per-element and growth-percent for every registered method.

# I13: capture build data before run profiles. Use a fresh directory for this integration SHA.
cd /workspaces/ryo-build/integration/crates/ryo
set -euo pipefail
CAP=$(mktemp -d)
BUILD_PROFILE="$CAP/build"
CRATE_BENCH="$CAP/bench"
benchmark-collector build-profile --out "$BUILD_PROFILE"
# Exit 0; per-linked-image P39-binary-bytes and actual unit P40-compile-s, with original build receipts.
benchmark-collector profile crate:ryo_language --by-crate --observers all --out "$CRATE_BENCH"
# Exit 0; by-crate.json and raw bench observer files for ryo_language.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/$work-zero"
done
# Each exits 0; positive P6 with stacks on each ordinary workload, P12 from the matching zero-file startup.
# I14: after benchmarks I18, validate every library measure against the matching original captures.
for work in fastapi dagster hono ripgrep root; do
  WORKLOAD="$CAP/$work"
  ZERO_FILE="$CAP/$work-zero"
  python3 "$C/benchmarks/verify.py" matrix-set "$BUILD_PROFILE" "$CRATE_BENCH" "$WORKLOAD" "$ZERO_FILE" ryo_language
  jq -e '.kinds["P6-samples"].ryo_language | .unit == "samples" and (.value | type == "number" and . > 0)' \
    "$WORKLOAD/by-crate.json" > /dev/null
done
# Each exits 0; check every linked image and unit, dimensions, units, targets, allocator calls and original stacks.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Exit 0 with the combined fastapi records. Use the external profiler join's test compositions for the kit itself.
export C CAP
export LANGUAGE_POINT_BINS="$artifacts/language-point-fixtures"
export LANGUAGE_POINT_ORACLE="$PWD/crates/outbound/idiomatic-sh-ryo-language/tests/fixtures/profile/counts.json"
bash "$C/outbound/language/point-captures.sh"
# Exit 0 with five combined tools, original meter.txt and closed trace. Apply profiling.md §9.2 and benchmarks
# P3.38 to the declared fixture point manifest, including language.project.file_entries. Require positive calls
# and exactly one (point, ryo_language, tool) row per expected triple. Exercise walked/library/unsupported and
# written/absent outcomes with exact counts, nonempty fill rows_in/rows_out, balanced spans and ordered quantiles.
# Price allocations/heap separately on one worker; require original calls/allocs/alloc_bytes and live/peak rows.
# Require controlled Callgrind Ir, perf transitions and positive samples, supported PMU values or evidenced refusal.
# Reject missing/duplicate tuples, absent artifacts, unsupported on a supported host, wrong workload or any diagnostic.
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
| read an environment variable in the kit (F11), or add any Cargo feature |
| time, count or trace anything outside the injected adapter, import ryo_profile, or build an adapter or a tool here |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| use `Option` in a public signature, a bare primitive, or any lint waiver (`#[allow]`, `#[expect]`, an allow list) |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
