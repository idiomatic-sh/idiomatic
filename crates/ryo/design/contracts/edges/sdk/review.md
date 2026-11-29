# edges/sdk: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.159)

Brief: briefs/rereview.md. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md,
leaks.md, gate-outcome.md, stub-compile.md, and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv, tests.tsv;
code read only through `git show` at 2a207464c (build 139) and f4ae3bd802 (main) in /workspaces/idiomatic-public-benchmark.

**Scripts.** All thirteen were run over a scratch copy of the contracts folder (`python3 -I checks/<script>.py <copy>`), so
coverage.py, tests-coverage.py and decisions.py wrote their files into the copy, not into the shared folder: check-plain,
check-types, check-quotes, check-graph, check-di, check-files, check-workorders, coverage, tests-coverage, leaks, dataflow,
decisions, check-ledger. Before: only check-files named this crate (3 lines). After: check-files 4 lines (below, D2),
check-workorders 1 line (the deliberate BLOCKED ON OWNER line, I1); every other script prints nothing for edges/sdk.
dataflow.py's failures after are none of this crate's (at the last run: scheduler `SpreadUseCase` and language `Connection`
unreached, and other crates' path steps: those crates are mid-review). Neither checks/stub-workspace.py nor cargo was run
(brief): A4, A5, B4, I5 and K3 are judged from stub-compile.md (re-run 29 Nov after the describe drop: 0 errors, 0 warnings)
and dataflow.md line 3 (the probe: 0 errors, 0 warnings), and from this review changing no public line of api.txt: every
edit is a tag, a comment line, or text in the sheet, summary and work order.

**Concurrent revisions read.** inbound/lint (REVIEW 29 Nov, A2) split `rows` into `RowsUseCase` with
`RowsUseCaseImpl::new(RowsPorts { lint, memory })`; outbound/scheduler (REVIEW 29 Nov, A2) made `workers_to_start` a use case
(`WorkersToStartUseCaseImpl::new(machine)`). The SDK's composition text follows both (sheet 5r).

## The checks

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt USE CASES, PORTS ("none"), FACTORIES ("none"), NO LONGER PUBLIC | none | PASS |
| A2 each use case one trait, one method | FAIL as written: the USE CASES are entry functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`), no trait; the `sdk` spec places entries ("one public function per resource and entry") and the owner set `new` + `lint` (24 Nov) | sheet decision 9 (owner): A2 reads "entry" for an edge | FAIL as written, pending decision 9 |
| A3 each port declared by its user | PASS: the SDK declares no port | the refusal port the composition needs is declared by lint, its user (sheet 5r) | PASS |
| A4 implementers have everything public | PASS (stub-compile.md: 0 errors, 30 of 30; re-run 29 Nov 0/0) | no public line changed | PASS |
| A5 everything else private, with a reason | PASS: every NO LONGER PUBLIC line has `--` and its reason; the composition and marker types are private | the six markers and `SdkRefusal` named as crate-private (sheet 5r, src/domain/wiring/types.rs) | PASS |
| A6 one factory per adapter, only edges call factories | PASS: an edge; FACTORIES none | none | PASS |
| A7 built API equals api.txt | FAIL: DONE WHEN read the listing without features, but `print_measurement` (api.txt line "pub use ryo::linter::print_measurement") is behind `bench-hooks` (@2a207464c:crates/ryo/crates/sdk/src/resources/linter.rs:10) | listing lines read `--all-features`, as build 139's ci/scripts/checks/sdk_api.py:212 does; tag on the api.txt line | PASS |
| B1 no Option | PASS (check-plain: 0) | none | PASS |
| B2 no bare primitives | PASS (check-plain: 0) | none | PASS |
| B3 one definition per concept | PASS (check-types: 0 defined twice; the SDK defines 5 types and re-exports the rest) | none | PASS |
| B4 variants and fields listed | PASS (stub compile) | none | PASS |
| B5 no layout word | PASS: the SDK's own items name none; `Slot`, `HostRow`, `Row`, `RowCount` are re-exports, judged on lint's and table's listings | none | PASS |
| C1 long-lived dependencies through `new` | PASS: `Linter::new` composes once; `query::*` are one-shot entries composing per call (tip signatures) | none | PASS |
| C2 no method takes or returns a store | PASS (check-di: nothing for edges/sdk) | none | PASS |
| C3 methods take only what they act on | PASS: `lint(Vec<LintRequest>)`, `validate(&Languages, ValidateRequest)`; the entries' parameters are the composition's inputs | none | PASS |
| C4 generics; one env past three dependencies | FAIL: two answers for `Linter`'s field: api.txt and sheet 5a a type alias over `LintUseCaseImpl<..>` with `Ld`/`Ca`/`Gl`/`St`, moves rows 42/46 and sheet 5s `Box<dyn LintUseCase>`; 5a's `Ld` in form A while the probe uses form B | sheet 5r writes the composition once, as dataflow_paths.py `compose`: `Box<dyn LintUseCase>`, six form-B marker types, `LintPorts` field by field; api.txt line tagged | PASS |
| C5 `dyn` only per call, file or job | PASS: `Box<dyn LintUseCase>` per call, `Arc<dyn SchedulerPort>` per set or job, lint's `Arc<dyn CachePort>`/`PathGlobsPort` per call, the corpus closures per root | none | PASS |
| C6 only edges name concretes | PASS: this is an edge | none | PASS |
| C7 fixtures implement each port; one test through fakes | FAIL: no tests.tsv row drives the crate through a fake (row 71 named none) | row 71: scheduler's `CountingSchedulerFake` handed through `WorkerPool::over`; dev-dependency `idiomatic-sh-ryo-scheduler` with `fixtures` | PASS |
| D1 spec matches namespace | PASS: the `idiomatic.arch/sdk` spec (PATTERN.md section 4: "resources re-exporting the inbound crates' surface") and `crate-sdk`; as at build 139, no nu-hex placement for the SDK (tip tastemaker.toml:179: "sdk its entries") | summary no longer claims a `nu-hex-sdk` entry (J3) | PASS |
| D2 files named by primitive | FAIL (check-files: moves.tsv:37 and sheet:355 `src/resources/languages.rs`; sheet:352 `src/resources/linter.rs` holds re-exports) | 5t list rewritten (the dropped operator/relation/describe files gone; module files say "`mod` lines only"); the shared marker types go to the `sdk` spec's own-domain files `src/domain/wiring/types.rs` (3 new moves rows); decision 8 for `languages.rs` | FAIL: 4 lines. `resources/linter.rs` and `resources/query.rs` are the `sdk` spec's `resource` template (each resource's `pub use` lines live there; its `list-matches-source` reads `src/resources/*.rs`), which check-files.py does not know (Needs other crates 3). `resources/languages.rs` (2 lines) waits on decision 8 |
| D3 behaviour is a trait in interface.rs | PASS: an edge has no concept of its own; the composition is the `sdk` spec's `composition.rs` | none | PASS |
| D4 length, no catch-all names | PASS: no catch-all name; no file over the rule is planned | none | PASS |
| D5 imports allowed; IMPORTS equals MAY IMPORT | FAIL (Read; check-graph passes): MAY IMPORT names `-project`, a package no listing has (application/project is `idiomatic-sh-ryo-cross_file`), and keeps "rayon only while decision 2 is unanswered" after decision 2 was accepted; sheet 9 still says rayon | brief item 3 and moves row 3: `-cross_file`, thiserror only, dev-dependencies stated; sheet 9 bullet tagged | PASS |
| E1 no open tm-violations row | PASS: V69 and V88 FIXED | none | PASS |
| E2 crate entry and spec at the new path | PASS: tm-entries.md `crate-sdk` and `idiomatic.arch/sdk` at `crates/edges/idiomatic-sh-ryo-sdk` | none | PASS |
| E3 old-path rules have new versions listed | FAIL: the `idiomatic-rust` `test-contracts` (tip tastemaker.toml:125, 36 `ryo::` paths) is carried in tm-entries.md as "the 35 SDK paths of line 125" with no new list; 9 of them name dropped or renamed items | sheet 5r "Tastemaker paths (E3)": the new list, path by path | PASS (the tm-entries edit is Needs other crates 4) |
| E4 relied-on rules drafted | FAIL: tests.tsv row 84 relies on `the-sdk-picks-nothing-below`, drafted nowhere | drafted in sheet 5r (intent, include/exclude globs, findings, three scenarios); brief item 7's grep holds the promise until it is placed | PASS (placement is Needs other crates 5) |
| F1 each live gain names a listing item | FAIL: the brief said "perf-gains.tsv rows naming edges/sdk: 2, 17, 37, 52, 54"; row 37 names edges/cli | brief item 5: rows 2, 17, 52, 54 (Cache, Linter::lint, Linter::new's `Stores::new()`); 37 held by naming no allocator | PASS |
| F2 hot data stays in the store | PASS: the SDK holds no cell, reader or table; reports are moved | none | PASS |
| F3 allocation and crossing tests | PASS: row 74 (one crossing per call); no hot code, inbound/lint's allocation test covers the path (sheet 7) | none | PASS |
| F4 PERF TO HOLD complete and accurate | FAIL: credited the SDK with the double admission (lint's, programs'), K's store (cache's, lint's), and omitted "never +0.5%" | brief item 5: the one improvement gate-outcome.md assigns (keys only when the cache keeps, row 10, +600 M instructions on Root, the Tastemaker check after it moves: OWED here); the others named as carried by absence; the bar clause completed | PASS |
| G1 benchmarks still build | PASS: every SDK name in benchmarks/sheet.md and dataflow.md paths is on the listing or renamed there (`Language` -> `LanguageConnection`, `ObservationKind` -> `CellKind`) | none | PASS |
| G2 stderr keys and tracing events | PASS: `print_measurement` re-exported from lint, which keeps the `CHECK_SESSION live` keys; `ryo::node_counters` emitted by lint (sheet 8) | none | PASS |
| H1 Owns is one thing | FAIL: "what a user of Ryo calls, and the composition behind it" | "the composed calls a user of Ryo makes" (api.txt header, sheet 1) | PASS |
| H2 perf levers change inside the crate | PASS: the cache mode and the store opening are the SDK's alone (sheet 7) | none | PASS |
| I1 no open choice | FAIL (Read; the script printed nothing): "rayon only while decision 2 is unanswered"; "Open for the PM: .."; moves row 43 told the builder to ask validate on "that rule's text", which the edge no longer holds once `lint` takes the requests (sheet 5d ADV) unless it copies every query before every call | rayon gone; item 8 closed; the refusal moved to build 139's place through a lint port (sheet 5r); one deliberate `BLOCKED ON OWNER: DECISIONS.md 20.8` line for `languages.rs` | FAIL by design: the BLOCKED ON OWNER line (decision 8) |
| I2 moves cover every file | PASS (coverage.py: 13,719 tip files, 0 failures) | 3 `new` rows (src/domain files) | PASS (re-run: 0 failures) |
| I3 tests carried; port contract tests | PASS (tests-coverage.py: nothing) | row 68 carries promise 7 | PASS (re-run: nothing) |
| I4 DONE WHEN commands run as written | FAIL: `<tree> <images>` placeholders; "and ryo::linter::print_measurement exists" is prose; "73 tests" (tests.tsv lands 90 here); `cargo tree` "lists exactly the crates of 3" named `-project` | every line a command with its printed result; images and gate lines with real paths; 90 tests; a grep for `print_measurement` | PASS |
| I5 contracts compile together | PASS (stub-compile.md 29 Nov: 0 errors, 0 warnings) | no public line changed | PASS (by the same result; the reconcile pass re-runs it) |
| J1 quotes match | PASS (check-quotes: 0 failures) | new quotes `session/entry.rs:200` and `:188-199` read with `git show` | PASS (1,677 quotes, 0 failures) |
| J2 ledger fates | PASS (check-ledger: 0) | none | PASS |
| J3 summary matches the listing | FAIL: summary still showed `query::describe`, `operator::*`, `relation::*`, `ryo_describe` re-exports, 17 crates with describe and rayon, 134 items, a `nu-hex-sdk` entry; brief counted 113 lines, 81 rows, 73 tests; decision 4's text says three names, the listing has five | summary rewritten against the listing (116 lines, 95 re-exports, 16 crates); brief counts from the files; decision 4 annotated | PASS |
| K1 nodes and edges match the listing | FAIL: the SDK body had no `implements` edge for the six environments it fills; its use lines named `ryo_cache::CachePort` (lint's since SURFACE 28 Nov) and missed lint's `cache`/`corpus` factories; dataflow_paths.py gives `Linter::new` and `query::run` a `ryo_python::linked` build (the SDK never links a language), gives `WorkerPool::over` a `rayon_over` build (the caller builds it), has no node for `From<Workers>`, and still calls `LintUseCase::rows` | api.txt: an IMPLEMENTS paragraph (six environments; `RefusalPort` once lint lists it), parseable lines for `RowsUseCase` and `WorkersToStartUseCase`, stale names fixed. Re-run DAG: the SDK body implements the six environments and calls `LintUseCase`, `RowsUseCase`, `SchedulerPort`, `WorkersToStartUseCase`, `ValidateUseCase` | FAIL: the compositions in checks/dataflow_paths.py (Needs other crates 2) |
| K2 dataflow.py passes | PASS (0 failures) | none | PASS for edges/sdk (the failures after are other crates' mid-review edits) |
| K3 the composition probe type-checks | PASS (dataflow.md line 3: 0 errors, 0 warnings) | no public line changed | PASS (by the same result) |
| L1 no language concept outside languages | PASS (leaks.py: 0; the toml language in the edge's tests is allowlist row 9) | dev-dependency stated as test-only | PASS (the `ryo_python::linked` that dataflow_paths.py lists under the SDK's compositions is check data: Needs other crates 2) |
| L2 no rule or linter concept | PASS (leaks.py: 0) | none | PASS |
| L3 every relation and kind from a language | PASS: the SDK names none | none | PASS |
| L4 packs only under tools/ and languages/*/benchmarks | PASS: validate_contract.rs moved to benchmarks; neutral fixtures here (LEAK 29 Nov) | none | PASS |

**Fails before: 15** (A2, A7, C4, C7, D2, D5, E3, E4, F1, F4, H1, I1, I4, J3, K1). **Fails after: 4** (A2 pending decision 9;
D2 pending check-files.py and decision 8; I1, the deliberate BLOCKED ON OWNER line of decision 8; K1 pending
checks/dataflow_paths.py).

## Needs other crates

1. **inbound/lint: the refusal port (blocks the SDK's composition).** Build 139 asks validate inside the session, the rule's
   query in hand (@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200); the session moves to
   lint, the question must move with it, and lint may not import inbound/validate. Add, exactly:
   `pub trait ryo_lint::RefusalPort: Send + Sync`;
   `pub fn ryo_lint::RefusalPort::refusal(&self, ryo_ryoql::RyoQlQuery, &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal`;
   `pub enum ryo_lint::Refusal` with `Spanned(ryo_ryoql::RefusedQuery)` and `Unspanned`;
   `LintPorts` gains `pub refusal: std::sync::Arc<dyn ryo_lint::RefusalPort>`.
   Lint calls it only for a rule it refuses past `MissingParameter` and the kind check (build 139's `rule_error` order),
   moving the query and lending the declarations; `Spanned(error)` is `LintError::Rule { id, error }`, `Unspanned` keeps
   `Unrunnable { id, reason }`. Lint's sheet 5s ("the edge calls validate on the text of each Unrunnable rule") and the
   `LintError::Rule` tag change with it: the edge cannot find the text after `lint` has taken the requests without copying
   every rule's query before every call. The SDK implements the port privately (`SdkRefusal`, sheet 5r).
2. **checks/dataflow_paths.py (the compositions the DAG and the probe read).** Move `ryo_python::linked` out of
   `_LINT_PARTS` into the command line's composition only (the SDK takes `Languages` from its caller); make
   `"ryo::linter::WorkerPool::over"` build nothing (decision 2: the caller builds `rayon_over`); give `From<Workers> for
   WorkerPool` an entry building `WorkersToStartUseCaseImpl::new` and `factory::rayon` (dataflow.py reads no `impl` line
   as an entry today); `"ryo::query::run"` builds `RowsUseCaseImpl::new` and calls `RowsUseCase` (lint REVIEW 29 Nov,
   A2); once 1 lands, the SDK's and the command line's lint compositions fill `refusal`. Then re-run dataflow.py and the probe.
3. **checks/check-files.py.** Add the `sdk` spec's `resource` template to the edge roles: in `edges/sdk`,
   `src/resources/<resource>.rs` holds its `mod` lines and its resource's `pub use` lines (sdk 0.1.3 `resource` template and
   `list-matches-source` over `src/resources/*.rs`; PATTERN.md section 4). Clears `resources/linter.rs` and `resources/query.rs`.
4. **tm-entries.md, section 4 row 125 (`idiomatic-rust` `test-contracts`).** Replace "the 35 SDK paths of line 125" with the
   list in sheet 5r ("Tastemaker paths (E3)"); and in edges/sdk's `sdk` spec entry, the `reexports` example
   `ryo_corpus::PathGlobsError` is `ryo_lint::PathGlobsError` since DATAFLOW 29 Nov.
5. **tm-entries.md / tm-rules.md: place `the-sdk-picks-nothing-below` 0.1.0** as drafted in sheet 5r (tests.tsv row 84).
6. **edges/cli: fill lint's refusal port** in its own `query run` composition, as the SDK does (cli composes lint itself,
   cli decision 1); the same ten-line adapter over its `ValidateUseCaseImpl`.

## Owner questions (sheet section 10, summary "Your decisions")

- **8. `ryo::languages`: a resource of five re-exports, or the five names in `ryo::linter`?** A file of only `pub use`
  lines is what the `sdk` spec's `hollow-artifacts` refuses (its query counts no `use` item as a declaration), so the
  work order's `tm check` line cannot pass while decision 4 stands as accepted. **Recommendation: fold the five names
  (`LanguageConnection`, `LanguageName`, `Recognition`, `SourcePath`, `PrimaryFileRole`) into `ryo::linter`** beside
  `Languages`; every caller already rewrites these paths.
- **9. A2 for an edge.** **Recommendation: A2 reads "entry" for an edge** (the `sdk` spec's form and the owner's two
  calls of 24 Nov); a trait per entry would make every user import a trait to call `lint`.
