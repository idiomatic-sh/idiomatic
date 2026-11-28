# Adversarial review: benchmarks/sheet.md (bead ryo-fmx3.1.13.23.4.73, 28 Nov 2026)
Question for this sheet: does every benchmark (Ruff, Oxlint, Clippy, Tastemaker, provider benches, retention, Asymptote
ratchets, gate scripts) still build and measure the same thing against the 21 drafted listings? Method: every `ryo*::`
path in the TIP's benchmark code, extracted with a parser over 1,096 files (scratchpad `benchmarks/bin/names.py`),
checked against each listing as it stands on disk at 18:00 (sdk, lint, language, languages, ryoql, validate, relations,
table, corpus, scheduler, cli and execute were re-read after their own adversarial passes). Code: TIP `2a207464c`, MAIN
`f4ae3bd802`, read through `git show|grep|ls-tree` only.

## Blocking
**A1. The phase clocks the gate reads have no drafted source (sheet 5(c) promised "CHECK_SESSION live <keys>" unchanged).**
Three readers need the seven keys `prep admission read_parse first second project assembly`: the gate's identity step
asserts all seven (`build/tm-int/scripts/full.py:43-44`, `assert len(row['stages'])==7`); the `profile` ratchet fails on a
missing one (`profile_evidence.rs:11`, `:270` "invalid Ryo phase clock"); the Tastemaker check bench drops its parts
(`measure.py:46`, `:68`). Their source is the executor's `Clock` timings (`entry.rs:363`: prepare, read_parse, screen,
evaluate, project, assemble). Drafts: execute drops the timings "on the claim that only node_runs and nodes_made are read
... other readers not searched" (execute sheet.md:700-702); lint prints "load, scan, cross-file and decode clocks" (lint
api.txt:159), and `read_parse`, `first`, `second` happen inside one `scan` call per file, so lint cannot split them.
Fix applied here: 5(c) names the exact key set and its three readers; part 6 adds the key check; decision 8 asks the owner
(recommend: keep the keys). Needs execute and lint (below). Perf: the tip calls `thread_cpu()` at 68 sites
unconditionally, so build 139's figures already pay these clock reads per file; the fix keeps the same reads per file,
under `bench-hooks` only, never per step (row 42: "no system call per step run").

**A2. Decision 1 (the `tm` image replays through `Linter::lint`) claimed "the receipts must match as before" with no way.**
The receipt is a sha256 over the executor's own JSON line per answer row (`replay.rs:122` `digest`, `json_output.rs:81`
`write_finding`: `{columns:[[name,cell]..], key, rule, subject}`, lines sorted bytewise), and a capture is the executor's
`Input` (pack, `rules/query/query.ryoql`, hosted rows, parameters, `TM_CORPUS_INVENTORIES`/`TM_CORPUS_PROJECTS`, closed
inventories) decoded by `request_input` (`replay.rs:144-190`). `ryo::linter::Finding` carries rule, subject, key and the
named columns in order (lint api.txt:107-109), so the line can be rebuilt outside the engine. Fix applied: decision 1 now
says the bench package owns the capture decoder and `write_finding`'s byte form, and a probe on build 139 (SDK path
against executor path, every manifest of the identity step) must be byte-equal before the executor goes; a difference
goes to the owner. `--tm-batch-retained` has no gate reader (only `store_matrix.py`), and its meaning changes with the
cache (cache sheet.md:450).

**A3. The SDK listing does not offer two things a benchmark calls.** (a) The harness's `configuration_files` calls
`language.primary_role(ryo::languages::SourcePath(&file.0))` against `PrimaryFileRole::Configuration` (`adapter.rs:348-349`).
The draft reaches it as `LanguageConnection::project().primary_role(SourcePath)` (language api.txt), but the SDK
re-exports neither `SourcePath` nor `PrimaryFileRole` (sdk api.txt, `ryo::languages` has three items). (b) The Ruff
bench's `authored_queries_test.rs:36-88` builds `BoundObservationInput { name, columns, scope: ObservationScope::CrossFile }`.
ryoql lists the struct with no fields (ryoql api.txt:74); its fields today are values' `ObservationBindingName`,
`Vec<ObservationColumn>` and `StepScope` (`values/src/domain/observations/types.rs:56-62`). The first two are defined only
by lint (lint api.txt:76-77), which ryoql cannot import, and `StepScope` (operators) is not re-exported. The SDK listing
says `ObservationScope` "has no reader outside the SDK" (sdk api.txt:236): the Ruff bench reads it.

**A4. "Draft 0 internal names; restated: none" was wrong in effect.** No benchmark names an engine crate after the draft,
true, but every one changes code: `RelativePath` -> `FilePath` (319 lines in 108 files), `languages::Language` ->
`LanguageConnection` (4), `HostRelation { name, columns }` -> `{ declaration: HostedRelation }` and `HostColumn` ->
`HostedColumn` (2 + 7), `HostDeclaration` -> `HostedRelation` (3), `ObservationProducer` -> `ProducerSelection` (34),
`ObservationKind` -> `CellKind` (40), `ObservationColumnName` -> `ColumnName` (16), `ValidateRequest.query` -> `.text` (2).
Fix applied: part 5 (e) lists every reached item, old and new, and the listing that offers it; part 6 restates them.

**A5. The Asymptote locks survive the move only if the run templates keep their captures.** Lock records are keyed
`tool = "bench/python/ruff"` (`1b70f0d0...lock:8`), the `{lang}`/`{linter}` captures of `languages/{lang}/benchmarks/linters/{linter}`
(`asymptote.toml:284`). The tree puts languages at `crates/languages/idiomatic-sh-ryo-{lang}` (PLAN Appendix A 1); a
template `crates/languages/{lang}/...` captures `idiomatic-sh-ryo-python` and orphans every bench, bench-timing and
profile lock (the ratchets restart from nothing, silently). Fix applied: part 5 homes row says how to write the template.

**A6. G10 pointed `memory-allocation` at "the store sheet's allocation test"; no sheet restores the test it runs.** The
operation runs core's `tests/allocation.rs` (the whole per-file path of `lint` over a fixture corpus and the fake
language, `fake/blocks-per-file-beyond-parser`; `@f4ae3bd802:crates/ryo/crates/core/tests/allocation.rs:11` reads
`lint::fixtures`). The store sheet carries operators' and language's allocation tests, not this one; lint has none.
Fix applied: G10 names lint as its home. Needs inbound/lint.

## Other findings (fixed in the sheet)
- G11 named two measures; `fillers` prints three (`ns-per-element`, `ns-per-element-4n`, `growth-percent`, bench.rs:178-180),
  and it names `NodeTable`, `FilledColumns`, `Wanted` (bench.rs:13), which the language draft removes: it must be ported
  (languages sheet section 8 does), to the store's real column writer, else `ns-per-element` measures a different sink.
- G12 was stale: `/workspaces/ryo-reference-images/2a207464c/` exists (27 Nov 10:24) with a `SHA256SUMS` equal to
  landing-139's (checked: vec `e7917459...`, tm `19a64d6f...`). The gate still names `5e10c3cbd` (G13).
- References: the restored corpora at `build/corpora/<c>/root/` are clean, unpatched checkouts. Run here with the gate's
  request construction (price.py `inputs()`), build 139's `vec` from the 2a207464c references gives findings byte-equal to
  `g59latest63-{fastapi,django,pandas}.findings.jsonl` (0 missing, 0 extra each). The spike's "request problem" is gone.
- The `commands` and `distribution` benches are not carried: the cli draft follows main's cli spec 0.13.0, where the owner
  removed them (`@f4ae3bd802:tastemaker/specs/cli/0.13.0/CHANGELOG.md:5`); the sheet had put them "with the command line".
- Micro-benches: core's `scheduler` bench builds against the scheduler listing (`sequential`, `rayon`, `rayon_over`,
  `SchedulerPort`, `JobCount`, `JobNumber`, `WorkerCount` all offered); core's `corpus` bench needs adapting (`ignore(root,
  files, skipped)`, `inventory(listing)`, `CorpusFile.bytes: Arc<[u8]>`).
- Provider benches name `ryo::languages::*` today (go: `parse_engine`, `ParseRequest`); after the draft they import
  `ryo_language`, the contract their own crate implements. The rule in part 1 now says so.
- `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`: no gate tool reads them (`startup-nine.py:20`
  discards stderr; grep of the 15 gate tools). They are not gate-held; `distinct_pairs` is read optionally by the profile.
- No listing states derives. The harness clones `Languages` (`adapter.rs:64`) and the engine bench calls
  `Languages::default()` (TIP derives `Clone, Debug, Default`, `sdk/src/domain/language/types.rs:175`); benchmark_contracts
  derives `Clone, Debug, PartialEq, Eq` over `Skipped`, `FilePath`, `RuleId`.

## Performance
No live perf-gains row is code of this sheet (none names `benchmarks`). Each image crosses into Ryo once per process
(`Linter::new`, one `lint`, `print_measurement`); the harness once per case; nothing per file or cell. The only hot-path
risk this sheet can cause is measurement: A1's timings must be taken per file under `bench-hooks`, as the tip takes them,
never per step or per cell (row 42). Decision 1 keeps row 17 (the captured rounds go to `lint` as rounds); the digest is
computed after the run, outside every timed cell (the check's CPU, peak, ten-worker, warm and one-edit cells run `tm check`,
`keeper-live.py:46`). Start-up of the check: build 139 measured the executor's replay start-up (it builds
`Catalog::from_readers` before the manifest, `replay.rs:146`), the new tree measures the SDK's; stated in decision 1.

## Needs other sheets
- **application/execute**: `ScanCounters` gains three timings under `bench-hooks` (`read_parse`, `screen`, `evaluate`, thread
  CPU seconds, taken where the tip's `Clock` takes them, per file); the "other readers not searched" note is answered (A1).
- **inbound/lint**: `print_measurement` keeps the `CHECK_SESSION live` line with `calls requests failed_calls prep admission
  read_parse first second project assembly` (prep = load, first/second from execute, project = cross-file, assembly =
  decode and delivery, admission = worker CPU less the rest); restore core's `tests/allocation.rs` as lint's (A6).
- **edges/sdk**: re-export `ryo::languages::{SourcePath, PrimaryFileRole}` (A3a) and the field types of `BoundObservationInput`
  under `ryo::query`; correct "`ObservationScope` has no reader outside the SDK" (A3b).
- **domain/ryoql** and **inbound/lint**: one definition of `ObservationBindingName` and `ObservationColumn` (ryoql, the lower
  crate; lint imports it); ryoql lists `BoundObservationInput`'s fields (A3b).
- **outbound/language**, **inbound/lint**: state the derives benchmarks rely on (`Languages: Clone + Debug + Default`,
  `LanguageConnection: Clone`, the report types `Clone + Debug + PartialEq + Eq`).

## Not fixed
- The capture-equivalence probe (A2) is designed, not run: it needs the bench package written.
- Dagster and the TypeScript and Rust references were not re-run against the restored inputs (only fastapi, django, pandas).
