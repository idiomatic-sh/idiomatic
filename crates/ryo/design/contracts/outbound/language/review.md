# outbound/language: re-review against REVIEW-CHECKLIST.md (29 Nov)

Bead ryo-fmx3.1.13.23.4.152, brief `briefs/rereview.md`. Read: the checklist, PATTERN.md, mechanisms.md, checks/review-prechecks.md,
dataflow.md, leaks.md, gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, and this crate's sheet.md, api.txt, summary.md,
brief.md, moves.tsv, tests.tsv; code read at 2a207464c (build 139), f4ae3bd802 (main) and f0219b3b3 (build 133).

Scripts: every check of `checks/` was run on a private copy of the contracts folder (others edit the shared one), before and after the
revision. Not run, as the brief says: `checks/stub-workspace.py` and cargo. A4, A5, B4, I5 and K3 are judged from the last stub-compile.md
result (21 listings, 29 crates, 0 errors, 0 warnings; the probe 0 errors, 0 warnings per dataflow.md) and my own reading; the revision
changes listing lines, so the reconcile pass's stub run and probe decide them again (Needs other crates, items 1 and 8).

Scripted results for this crate. Before: check-plain, check-types, check-quotes, check-graph, check-di, check-ledger, coverage,
tests-coverage, leaks, decisions and dataflow printed nothing for it; check-files printed 7 lines (moves.tsv:15, :87-91, :93: `src/macros/*.rs`
and `src/contract.rs`); check-workorders 1 (brief.md:62, the gate line). After: all of them print nothing for it except dataflow.py, which
prints one line, `unreached: language: Connection` (Needs other crates, item 2). The other 12 dataflow lines of today's shared folder are
other crates' edits in flight (execute, scheduler, cli, the paths), none in this crate.

## The checks

| check | before | fix | after |
|---|---|---|---|
| A1 three public sections then NO LONGER PUBLIC | FAIL: the sections exist, but `LanguagePort` and its answers (api.txt:132-139, :265-274) sat under USE CASES although the sheet's Surface paragraph (end of 5w) calls it a port | moved under PORTS, tagged | PASS |
| A2 use cases one trait, one method; nothing else public but reachable types | FAIL on one line, else PASS under `use-case-methods`: `WalkUseCase` and `ProjectUseCase` are SDK-facing with `fixtures/contract.rs` (sheet 5t); the rest is what the nine languages (the adapters) must build (owner, 28 Nov: "except anything that might need to be public, so you fulfill the adapters"). One line was not reachable from anything: `reads<T>(T) -> Support<T>` (api.txt:263), main's `reads::<I: ReadItem>()` mis-copied as a constructor from any value | `reads<T>` to NO LONGER PUBLIC (`reads_manifests::<I>()` is the one reading answer, so `fail_support_built_without_an_item` keeps its meaning) | PASS |
| A3 each port declared by its user or a named shared crate | FAIL: the Surface paragraph named describe (dropped 29 Nov) among `LanguagePort`'s users | users now project, lint, validate and the edges (sheet 5w tag); port under PORTS | PASS |
| A4 everything an implementer needs is public | FAIL (read beyond the stubs, which do not build the languages' bodies): the 14 author-library services had no constructor (`pub struct ..Service`, no `Default`); `FixedWord`, `FixedNames`, `ProjectEntries`, `Refused`, `Resolved`, `EntryObservation`, `ManifestInput`, `Tree`, the four flow facts, `ResolvedTarget`, `ConfiguredFixture`, `ProjectAnswer`, `RefusedManifest` were opaque though the nine build or read them (git grep at 2a207464c: e.g. `Tree {` in 19 language files, `Resolved {` in 9, `FixedNames(` in 10); `Children` had no `Iterator` impl | the tip's fields listed on those 17 structs; each unit service (and `ConnectionService`) in FACTORIES with `Clone`, `Copy`, `Default`, as relations' unit services; `impl Iterator for Children` with `Item = Position` | PASS by reading; the stub run decides again |
| A5 everything else private with a reason | PASS: `file_source` and every NO LONGER PUBLIC line carry a reason (api.txt NO LONGER PUBLIC) | the review's removals listed with reasons under a REVIEW heading there | PASS |
| A6 one factory per adapter; only edges call factories | PASS: `outbound::language::factory::linked` builds `LanguageLinkedAdapter`, the edges call it (sdk, cli); `NumberedWalk::new` and the connection's construction are values' constructors a language's `linked()` calls | none | PASS |
| A7 built API equals api.txt line for line | FAIL: `pub mod ryo_language::contract` is one line, but under `--features fixtures` (the DONE WHEN listing check) the kit is about 60 public items (`Fixtures`, `Expected`, `node`, `name`, `span`, `want_*`, `Growth*`, `Collect`, 80 `<Relation>ExpectedRow`), and the nine build `Fixtures` | not fixed: listing them as the tip has them breaks B1/B2 (plain numbers, text, tuples, `Option`, `fn` types); owner question, sheet decision 11 / summary 11, recommendation (a) | FAIL (open: decision 11) |
| B1 no `Option` public | PASS (check-plain) | none | PASS |
| B2 no bare primitives | PASS (check-plain; the new fields are named types or newtypes, `FixedWord(pub u32)` and `ResolvedTarget(pub String)` the tip's newtypes) | none | PASS |
| B3 one definition per concept | PASS (check-types) | none | PASS |
| B4 every enum its variants, every struct its fields | FAIL by reading (the stub compile passes, its language stubs build no bodies): the 17 structs of A4 hid fields the nine use | fields listed (A4) | PASS |
| B5 no layout word in a signature | PASS: no rows/columns/`Vec<u64>`/slots on a public line (`Collect.words: Vec<u64>` stays opaque, kit only) | none | PASS |
| C1 long-lived dependencies through `new` | PASS: `NumberedWalk::new(W)`, `factory::linked(Languages)`, the connection's engines moved in once | none | PASS |
| C2 no store type in a method (check-di) | PASS | none | PASS |
| C3 methods take only what they act on | PASS: per-file calls take the file's request, tree and words; after M13 the `&mut Dictionary` handed to `fill` is the visit's own (`NumberedFile.fact_words`), as build 139 hands it (check_session.rs:1223) | none beyond F1 | PASS |
| C4 generics; env trait past three or another crate's service | PASS: `NumberedWalk<W>` one parameter; no service holds another crate's service | none | PASS |
| C5 `dyn` only per call or per file, never on a domain trait but the sink | PASS: `dyn NumberedReader` per worker, `dyn FileVisit`/`FactSource`/`FileProject` per file, `dyn TableFill` per column (allowed), `dyn RowWriter` per project row (owner-kept, `dyn-allowed`), `&'static dyn IdentifierTest` per prepared clause word (build 139's `fn` pointer at `pair_skip.rs:160`, preparation time) | none | PASS |
| C6 only edges name concrete implementations | PASS: no `factory` module named outside the edges; the nine name the author library's unit services as relations' are named | none | PASS |
| C7 a fixture per use case and port; a test through fakes | PASS: tests.tsv rows of the `LanguagePort` contract over `linked` and the fake, the fixture languages | none | PASS |
| D1 spec matches namespace | PASS: `nu-hex-language` (nu-hex 0.4.0, sheet 5u) and `crate-language`, tm-entries.md:113-114 | none | PASS |
| D2 destination files named by primitive (check-files) | FAIL: `src/macros/{fills,link,reads,statements,catalog}.rs`, `src/contract.rs` (moves.tsv:15, :87-91, :93) | each macro in the `service.rs` of the concept it expands (connection: `link!`, `catalog_names`, `language_crate_version!`; walk: `fills!` and the fill macros; project: `reads!` and its statements); the kit in `src/domain/connection/fixtures/contract.rs`, re-exported as `contract`; `macros.rs` left behind; 5t Files list rewritten | PASS (check-files prints nothing) |
| D3 a concept's behaviour is one trait on its service | FAIL: root free functions `fixed`, `syntax_error_rows`, `filled`, `filled_keyed` (api.txt:81-84) while sheet 5u puts them on `Connection`; `link` and `checked` free too (PATTERN.md section 2: no `pub fn` outside an impl) | `Connection` public with the four methods on `ConnectionService`; `LanguageConnection::new`; `impl TryFrom<&[NameText]> for CheckedNames`; old lines to NO LONGER PUBLIC. `absent` and `reads_manifests` stay free in the project use case's `service.rs` (the tip's home, not a domain concept) | PASS |
| D4 file length, no catch-all names | PASS before; the D2 placements were sized against the 400-line `file-length` rule (connection/service.rs about 290, walk/service.rs about 306, project/service.rs about 380, kind_index/service.rs about 215) | sizes stated in moves.tsv and 5t | PASS |
| D5 imports allowed; IMPORTS = MAY IMPORT (check-graph) | PASS | sheet 9's stale "add ... store" corrected to "table, tree, symbols, operators" | PASS |
| E1 no open tm-violations row | PASS: V14, V27, V30, V59, V70, V71, V86 all FIXED | none | PASS |
| E2 `crate-language` and spec entry at the new path | PASS: tm-entries.md:113-115 | none | PASS |
| E3 rules hard-coding old paths re-pointed | PASS: tm-entries.md lines 204, 234, 244 (collection-members, no-default-trait-methods, the templates) | brief 6 ui-case minimum corrected to the sheet's 8 `fail_*` | PASS |
| E4 new rules drafted | PASS: `static-domain-interfaces` (with `TableFill`, `RowWriter` allowed), `no-cell-copies`, `test-only-features` (tm-entries.md 5c, 6a) | none | PASS |
| F1 every live gain names a listing item that keeps it | FAIL: row 39's MOOT text says "the language keeps its per-file `FileWords`" (mechanisms.md M13, a REVERT), but the listing kept the one-dictionary design: `NumberedFile` lent no words, `WalkEngine::fixed_ids` and `FixedIds` (whose own tags say "only under symbols decision 3 (A)") stood; row 24 still said AT RISK though table S1 settled `TableFill::take` | `NumberedFile.fact_words` restored (the reader's per-file words over its language's base, cleared per file, numbered.rs:128); `fixed` is `Connection::fixed(&self, &Dictionary, FixedWord)`, place + 1 as at the tip; `fixed_ids`, `FixedIds`, `WalkRequest.fixed` to NO LONGER PUBLIC; moves rows 52, 53, 56, 66 and tests rows of the fixed word follow; row 24 closed | PASS |
| F2 hot data stays in the store | PASS: columns go by `TableFill::take`/`column`, no owned cell list public | none | PASS |
| F3 allocation and crossing tests | PASS: tests.tsv `allocation::language::..`, `a_second_files_fill_allocates_no_column`, `a_fill_crosses_once_per_column` | none | PASS |
| F4 PERF TO HOLD: cells, bar rule, G1, expected improvements | PASS in form (gate cells, the bar-cell rule, G1 +0.2%, "none of its own" as gate-outcome.md assigns none); row 39's text named `FixedIds` and the withdrawn 3.3 bar | text of rows 39 and the Tastemaker floor corrected | PASS |
| G1 benchmarks still build and measure the same | PASS: python `fillers` mapped by the benchmarks sheet (line 343, G11) | none | PASS |
| G2 stderr keys and events still produced | PASS: the gate reads no key this crate writes; the SPIKE `RYO_X_FILLS` counters stay private | none | PASS |
| H1 "Owns" one thing without "and" | FAIL: sheet section 1 "how a file is recognised, walked ..., and its relations filled ..., and how ... manifests are read; plus ..." | "The language contract: the one interface between a language and the engine." (old text kept in the tag) | PASS |
| H2 each perf lever changeable inside the crate | PASS: the numbered visit (row 5), the reader's per-file words (row 39), the fill's crossing shape (rows 24, 44) live in `NumberedWalk` and `connection/` | none | PASS |
| I1 no open choice; DONE WHEN lines are commands (check-workorders) | FAIL: brief.md:62 "gate-nocopy.md G1, G3, G4 lines ... print PASS; window-warm.py ..." | five command lines from gate-nocopy.md G1, G3, G4 and window-warm.py, each with its expected result | PASS |
| I2 moves.tsv covers every file; paths and ranges real (coverage) | FAIL by reading (coverage.py passed): `answers/**` was left behind whole while the listing keeps `Support`, `absent` and `declared::Manifest`; `kinds!` (relations moves.tsv:79-80, "to outbound/language") had no receiving row | `answers/**` split into six rows (two files' kept ranges to the project use case, the rest left behind); fixed_names split for D3; facts 29-35 (`place_word`) carried for F1. The `kinds!` rows conflict with relations' left-behind claim in coverage.py, so they are handed to the reconcile pass (Needs other crates, item 3) | PASS for this crate's rows; `kinds!` waits on item 3 |
| I3 tests.tsv carries every test, contract tests for adapters | FAIL: two destinations were prose (`(its work order: the fill contract)`, `(its work order: kinds!)`); the conformance row pointed at `src/contract.rs` | real files (`connection/service_test.rs`, `kind_index/service_test.rs`, `connection/fixtures/contract.rs`); fixed_names tests to `checked_names/value_test.rs`; the fixed-word rows restated on the file's own words | PASS |
| I4 every DONE WHEN command runs as written | FAIL: the gate line was prose; the test count said 58 against 72 rows (now 94) | commands with stated results; counts from the files (180 moves rows, 94 test rows, 682 public lines) | PASS |
| I5 the contracts compile together | PASS at the last stub-compile.md run (0 errors, 0 warnings) | the revision adds fields, impls (`TryFrom`, `Iterator`, `Clone`/`Copy`/`Default`) and moves lines between sections | PASS before; after: the reconcile pass's stub run decides |
| J1 quotes match the code (check-quotes) | PASS | none | PASS |
| J2 no trait without a fate (check-ledger) | PASS | none | PASS |
| J3 summary matches the listing in plain words | FAIL: promise 6 "fixed names are run ids", `fixed_ids` in the code block, `link` as the factory, no `LanguagePort` under PORTS, line counts 666/556 | summary rewritten on those points; decision 11 added | PASS |
| K1 dataflow.dot matches the listing | PASS at HEAD's dataflow.md | the listing's nodes change (`LanguagePort` a port, `Connection` new, `LanguageConnection::new`), so dataflow.py regenerates them | PASS after regeneration |
| K2 dataflow.py passes | PASS (nothing for this crate) | none | FAIL until item 2: `Connection` is reached only through the nine languages' calls, which their listing's `# CALLS` paragraph must name (dataflow.py takes a crate's own traits from no CALLS line of its own) |
| K3 the composition probe type-checks | PASS (dataflow.md: 0 errors, 0 warnings) | none here | pending: the probe calls `WalkEngine::fixed_ids`, `WalkRequest.fixed` and `ryo_language::link` (item 1) |
| L1 no language concept outside languages/ (leaks) | PASS | none | PASS |
| L2 no linter or rule concept (leaks) | PASS | the handed-over `kinds!` row carries a rewrite of its "clippy" doc line (item 3), which leaks.py flagged when I tried the row | PASS |
| L3 relations and words declared by a language | PASS: the crate names catalog relations only (`semantic-syntax`, `semantic-child` as the tip's projections) | none | PASS |
| L4 benchmark packs read by no Ryo crate | PASS | none | PASS |

Fails before: 15 (A1, A2, A3, A4, A7, B4, D2, D3, F1, H1, I1, I2, I3, I4, J3). Fails after: A7 (open, owner
decision 11); K2 and K3 wait on Needs other crates items 1 and 2; I5 and K1 wait on the reconcile pass's regeneration.

## Needs other crates (for the reconcile pass)

1. **checks/dataflow_paths.py** (the probe): `x_scan_body` drops `ryo_language::WalkEngine::fixed_ids(..)` and the `fixed: &fixed` field
   of `WalkRequest`, and passes the visit's `file.fact_words` to `file.facts.fill(..)` (as check_session.rs:1223), not the worker's layer;
   line 320's `ryo_language::link(..)` is `ryo_language::LanguageConnection::new(..)`. Then rerun `checks/dataflow.py`, which also
   regenerates dataflow.dot/.md/.mmd (K1).
2. **languages** api.txt: its `# CALLS` paragraph names `ryo_language::domain::connection::interface::Connection` (all nine call
   `syntax_error_rows`, python `fixed`, every `fills!` expansion `filled`/`filled_keyed`); this clears dataflow.py's `unreached: Connection`.
   Languages sheet and api: call sites become `ConnectionService.syntax_error_rows(..)`, `.fixed(..)` (with `use ryo_language::Connection`),
   `languages::fixed_names::checked(..)` becomes `CheckedNames::try_from(..)`, the author library's services are made by `Default`;
   python's fixtures `walked`, `walked_structured` and `WalkWords` take the reader's per-file `Dictionary`, no `FixedIds` (languages
   api.txt:126-148).
3. **domain/relations** moves.tsv rows 79-80 (`kinds!` "to outbound/language", left behind) are replaced by these two rows in
   outbound/language/moves.tsv (adding them here while relations still claims the files makes coverage.py fail):
   `2a207464c  crates/ryo/crates/relations/src/domain/kinds/service.rs  (whole)  crates/ryo/crates/outbound/idiomatic-sh-ryo-language/src/domain/kind_index/service.rs  rewritten  kinds! beside index_kinds, about 215 lines; the builder writes: L6 «number is its variant's cast to `u16`: clippy leaves the casts of a macro to the crate that defines it, and this crate's own» -> «number is its variant's cast to `u16`: the compiler's cast lints leave the casts of a macro to the crate that defines it, and this crate's own»`
   and `2a207464c  crates/ryo/crates/relations/src/domain/kinds/service_test.rs  (whole)  .../src/domain/kind_index/service_test.rs  signature  its 4 case rows over ryo_language::kinds!` (tests.tsv already points there).
4. **domain/symbols**: api.txt:138 and sheet line 9 still say the language's `fixed` is `WalkEngine::fixed_ids` (a per-language `[TextId]`
   table); under decision 3 (B), restored by M13, it is place + 1 in the file's own words (`Connection::fixed`). Symbols' `Dictionary`
   (`FrozenDictionary::layer`, `Dictionary::clear`, `Intern::reserve`) is all `NumberedWalk` needs; no new symbols item.
5. **application/execute**: wherever its sheet or listing says the worker's layer is the `&mut Dictionary` handed to the language's
   `FactSource::fill`, `named` or `render`, it is the visit's `NumberedFile.fact_words` (build 139's `fact_words`, check_session.rs:1223);
   the operators' own words (`FileResources.words`) are unchanged.
6. **project, lint, validate, edges**: no change of names; `LanguagePort` only moved section. Project's population reads `ProjectAnswer`
   and `RefusedManifest` by the fields now listed.
7. **DECISIONS.md and START.md**: regenerate with `checks/decisions.py` (this crate gains open decision 12.11); I ran it only on a copy.
8. **The stub run** (`checks/stub-workspace.py`): new notation in this listing it must take: `pub type ryo_language::CheckedNames<'n>::Error`
   (a generic `Self` on a `TryFrom` impl), `impl Iterator for Children<'_>` with its `Item`, struct fields on 17 structs, `Clone`/`Copy`/`Default`
   on 15 unit services.
9. **checks/check-plain.py**: a `fixtures` exception if the owner takes decision 11 (a).

## Owner questions

- **Decision 11 (sheet section 10, summary 11): the test kit's ~60 items.** Recommend (a): list them as the tip has them, behind
  `fixtures`, and give check-plain the test-fixtures exception Tastemaker's no-bare rules already have; the alternative renames about 25
  kit types across the nine languages' fixtures. Until it is answered A7 cannot pass.
