# System review of the contract sheets (bead ryo-fmx3.1.13.23.4.76, 28 Nov)

Owner: "after, have a fresh agent do an adversaril review of the system at large. use a bead fpr the review and edits".
Inputs: the 24 adversarial reviews' "Needs other sheets", briefs/system-review-notes.md, perf-gains.tsv (57 rows),
shared-vocabulary.md, every api.txt and the sheets' sections 5-7. Every edit is in place, tagged "SYS 28 Nov"; every
sheet carries a "System review (28 Nov)" STATUS line. Checks after the edits: quotes 1,645 / 0 failures, types 597 / 0
(none twice, none undefined), graph 21 sheets / 0, ledger 305 / 0.

## Owner decisions (each also on its owning sheet)

Decided (owner, 29 Nov: "Accept all picks for now is good"): all four. O1, O3 and O4 were made 28 Nov; O2 is accepted 29 Nov.

**O1. The tree of one file becomes its own crate, `domain/tree`** (table sheet decision 7). Example: the table listing
now holds the table (`Tables`, was `TablePort`; `TableRead`, `TableWrite`, `TableFill`) and, after this review, the tree:
```
pub fn ryo_tree::TreeRead::implied_of(&self, Position) -> Implied          // execute
pub fn ryo_tree::TreeWrite::set_syntax_acceptance(&mut self, SyntaxAcceptance)  // python walk.rs:114
```
27 tree calls and 11 words moved down from the language. Why: aim 3 (a perf change to the tree's indexes must not
reopen the contract variant C is proving) and "one thing" per crate; nothing in one names the other but `Position`,
`Offset`, `Count`. What we get: `ryo_tree` beside `ryo_table`, a prefix change on these lines, no signature change.
Pick: **split, at the build, once variant C has decided the table half.** Made 28 Nov (owner: "can you find other
instances of this. just make the split now"; bead ryo-fmx3.1.13.23.4.105): **split now.** `domain/tree` exists (sheet,
api.txt, summary), second in the domain order; it also holds the concrete `FileTree`/`FileTreeWriter`/`KindSet` (from the
store), `KindBits`/`FieldCode`/`PropertyId` (from the table), the eleven held tree words and `ChildOrdinal` (from
relations). The language and execute import `tree` and no longer `store`; the store imports `table, scheduler`.

**O2. The edges row allows re-exports of the types an inbound request or report names** (sdk sheet decision 7).
Example: `pub use ryo::linter::CorpusListing = ryo_corpus::CorpusListing;` (needed to write
`Corpus::Disk(CorpusListing::Listed(..))`), `ryo::languages::{SourcePath, PrimaryFileRole}`, `ryo::linter::RuleId =
ryo_plan::RuleId`, 35+ such lines. Why: PLAN Appendix A section 2 says "inbound, plus the factories"; without
re-exports the SDK must keep private copies and translate, which the owner removed. What we get: one definition per
concept, users' names unchanged. Pick: **widen the row** (check-graph.py already allows it).
Accepted 29 Nov (owner: accept all picks for now): the edges row is widened; an edge may also re-export the types an
inbound request or report names (sdk decision 7, accepted with it).

**O3. `PlanInputs::roots` goes; `queued_walk` reads the tree input** (operators sheet decision 6, unchanged). Example:
`fn roots(&self, root: PlanNodeId) -> Candidates<'_>;` (main physical_plan/types.rs:132) has no `PlanInput` variant
and no operator of the draft reads it. Why: a call no plan can produce is a half-way state. What we get: the tree is
one input (`PlanInputs::tree`), read in place. Pick: **replace by `PlanInput::Tree`** (ledger fate replaced-by). Made 28 Nov (owner: make it now): replaced;
`roots` and `Candidates` are under operators' `# NO LONGER PUBLIC`.

**O4. Project's `Reuse` (a node result seeded across requests, project P4) is not carried until measured.** Example:
the tip's `exec.run_memo[i] = Some(table)` (session.rs:217); `FileBuffers` has no entry for it. Why: no perf-gains row
measures it alone; carrying it means a seeding call on operators' `FileBuffers` that only it would use. What we get:
a smaller operators surface; the subject restriction (row 23's measured half, 29.3 -> 3.6 CPU-s) IS carried.
Pick: **not carried now; a perf bead measures it after the build.** Made 28 Nov (owner: make it now): not carried;
no listing has a line for it.

## Blocking findings, fixed (where)

S1. **TableFill by value vs pooled columns** (language L1, store S5, execute N7, PM note). Settled on the table:
`TableFill::take(&mut self) -> Vec<CellWord>` lends the store's spare column, `column(Vec<CellWord>)` adopts it; object
safe, per column. Store implements `WorkerWriter::take` (was PENDING); language's `FactSource::fill` doc says take
and hand back; execute's sink is the store writer, so the per-cell copy is gone. Rows 24, 25, 37 keep their
zero-allocation fill. (table, store, language, execute)

S2. **Tree reads with no owner and the language <-> store cycle** (language L5, languages A1, execute B9, screen 4,
store S6). One owner: the table listing's tree half (`TreeRead`, `TreeWrite`) plus the words the store needed from
the language (`Implied`, `KindsPresent`, `Embedded*`, `SyntaxAcceptance`, `Diagnostic*`, `TreeImpact`); the store
implements and lists every call inherent (`classify_written_fields`, `kind_codes`, `ordinal_of` inherent only);
`starts`/`ends` become `starting_at`/`ending_at` probes. The store's IMPORTS is `table, relations, scheduler`; the
language -> store import is one way. `FileTree: Send + Sync` (languages A2). (table, store, language, languages)

S3. **No `Send` form of a table** (lint L7, store S4, project V2, scheduler A2, row 18). `Tables::Packed: TableRead
+ Send + Sync + 'static`, `pack` once per table leaving a worker, `lend` once per job; store's `PackedTable` (the tip's
`population::Words`). Project's `receive` packs, `Handover`/`CrossFileAnswers` hold packed tables, `run` takes lint's
store opener `&St` instead of `&mut [S]` and drops every `Send` bound; lint passes the same opener; no `Store` ever
leaves its thread. Row 18 has a carrier. (table, store, project, lint, sdk)

S4. **Operators' missing accessors.** `PreparedProgram::call`/`inputs` (screen A4; carrier of row 35), `refused` and
`rule_demands` (programs V4/V5), `subject_scope` -> `SubjectScope` + `RunPhase::AfterLastFile(AdmittedSubjects)` (row 23; OWNER 28 Nov no Option: were
`subject` and `PlanInputs::subjects` returning `Option`), `PlanInputs::phase` with `RunPhase` (the tip's
`after_last_file`, project V6), `FileBuffers::counts` -> `RunCounts` outside `profile` (execute B4),
`OperatorName::word`/`find` (`OperatorCatalog::word`/`find` since DOMAIN 28 Nov; describe, ryoql, sdk, Tastemaker; `find -> OperatorLookup` was `named -> Option`). `FileBuffers::store`/`into_store` already existed.

S5. **Programs' input -> relation map** (execute B5, operators review). Plan promises `RelationInput(n)` reads
`Plan.relations[n]` and step n = `PlanNodeId(n)`; programs lists `Programs::input(RelationInput, LanguageNumber)` and
`Programs::input_unclaimed(RelationInput)` (OWNER 28 Nov no Option: was one `input` over `Option<LanguageNumber>`)
-> InputSource { Filled, Named, Project, Hosted, Absent }`, resolved at load. (plan, programs)

S6. **Renames from the shared vocabulary.** `TableRead::Cursor`, `PlanInputs::Input`, execute `ScanInputs`, lint
`Corpus::Disk(CorpusListing)`; symbols' stale line dropped. `ParameterName` moved to operators (ryoql names it, so
plan was too high); `ObservationBindingName`/`ObservationColumn` moved to ryoql (`BoundObservationInput`'s fields).

S7. **SDK/lint composition.** Every part named: `Cf`, `Gl` (`Box<dyn PathGlobsUseCase>`, corpus' new forwarding
impl), `Ca` (`Box<dyn CachePort>`), `Sd` (`Arc<dyn SchedulerPort>`), `St` (one opener for scan and cross-file jobs);
`Languages`/`LanguageConnection: Clone`, `LanguagePort` forwarded through `Arc<L>` and `&L`; lint promises rule ids
are query places from 1 and the SDK composes the spanned refusal by validate (no `refuse` part). (sdk, lint, language,
corpus, cli)

S8. **Corpus vs cache on hashing.** Corpus decision 3 holds: corpus hands `Stamp`; the cache makes the digest, only for
a file whose stamp moved; the whole-session stamp types stay in the cache (cache 5e and NO LONGER PUBLIC corrected).

S9. **All file bytes held before the workers start** (corpus 1, cache N2). Lint step 6 reads every file inside its job;
step 2 keeps no bytes. Memory no longer scales with the workspace. (lint)

S10. **Phase clocks the benchmarks read** (benchmarks A1). `ScanCounters.clocks: ScanClocks { read_parse, screen,
evaluate }` under `bench-hooks`; lint's `print_measurement` keeps the `CHECK_SESSION live` keys `calls requests
failed_calls prep admission read_parse first second project assembly`. (execute, lint, benchmarks)

S11. **One scan per file across requests with different host rows** (lint L5). `EnabledRule.request: RequestPlace`
indexes `ScanFile.hosted: &[&[S::Table]]`. (execute, lint)

S12. **New, found tracing path (b): the split borrow.** Lint decodes answers (store) with the worker's layer and calls
`receive(.., &mut S, &Dictionary)`; `ScanScratch::store()` and `symbols()` cannot be held together. Fix:
`ScanScratch::parts(&mut self) -> (&mut S, &Dictionary)`. (execute)

S13. **New: `ScanFile.observe` lent a non-`Sync` `&dyn FileProject` to every worker** while project's population
requires `Sync`. Fix: `trait FileProject: Sync` on the language listing (one place, both sides agree). (language)

S14. **Benchmarks.** A3: `SourcePath`, `PrimaryFileRole`, `ObservationBindingName`, `ObservationColumn` re-exported;
`BoundObservationInput`, `QuerySpan` list fields; `Check: Send + Sync` (was `CheckUseCase`). A6: lint restores the whole-path
allocation test. Rows 55-57 have tool rows. Stale "54 rows" and the old row-54 figure (1,257.5 -> 480.1 MiB, which is
row 7's) corrected in table, store, scheduler, sdk, programs, plan, execute, validate, describe, corpus and INDEX.

## The three paths, at each crate boundary (what each hands the next)

(a) `ryo query run`, one Python file: cli `run(RunArguments, &Edge)` -> composes `LintUseCaseImpl` (cache `discard()`,
`Stores::new()`) -> `LintUseCase::rows(RunRequest, &dyn MemoryPort)` -> ryoql `Parse::modules` + `Check
::check` -> `CheckedQuery` -> programs `Load::load` (plan `lower` -> `Plan`; `logical` -> operators
`Prepare::prepare` -> `PreparedProgram`) -> `Programs` (frozen, Sync) -> screen `prepare(&Programs, &ScreenLanguage)`
-> `Screens` -> scheduler job: `stores(active)` -> `S`; execute `open(ScanInputs, S)` -> `ScanScratch`; per file
`scan(ScanFile, &mut ScanScratch, &mut FileAnswers<S>)`: language `WalkEngine::open` -> `NumberedReader::visit`
into `&mut FileTree` -> operators `run(&PreparedProgram, node, &mut FileBuffers<S>, &mut impl PlanInputs, ..)`; fill on
first use `FactSource::fill(.., &Demand, &mut Dictionary, &mut dyn TableFill)` with `take`/`column` -> answers as
`S::Table` -> lint decodes via `parts()` -> `RunReport`. Breaks found: S1, S2, S4, S5, S12; all fixed.

(b) Ruff bench, fastapi, ten workers, cross-file, warm rerun: image -> `sdk::Linter::new` (parts as S7) ->
`lint(Vec<LintRequest>)` -> load once -> corpus per (root, given files), `inventory(listing)` per request -> cache
keys by `Stamp` (digest only where moved) -> ten jobs, each `stores(active)` and `open` -> scan per file (read inside
the job, handed `Handover::file()` as its `CrossFilePort`) -> `receive(FileHandover, &mut S, &Dictionary)` packs -> `Handover` (Send) to the
coordinator -> `project_population` once per project -> `run(CrossFileRun, Handovers, &St)`: each cross-file job opens
its own store, inputs `S::Packed` read in place, `phase() = AfterLastFile`, subject restriction -> packed answers ->
assembly -> `print_measurement` -> cache keep. Warm: full hit answered before preparation from kept records.
Breaks found: S3, S9, S10, S11, S12, S13; all fixed.

(c) `tm check` through the SDK: Tastemaker's adapter -> `Linter::lint` with an ordered batch (row 17) of
`LintRequest { rules, corpus: Corpus::Given(..), hosted, observations }` -> lint as (b) -> `Vec<Result<LintReport,
LintError>>`; `Unrunnable { id }` -> the SDK calls validate on rule `id`'s text -> `LintError::Rule { id, error:
RefusedQuery }`; describe through `ryo::operator`/`ryo::relation` (names via `OperatorCatalog::word`). Breaks found:
S6 (observation types), S7, S14; all fixed. Not re-checked: the adapter's every call site (sdk sheet's migration list).

## The three aims

Aim 1, perf rows. Carriers changed in perf-gains.tsv: 3 (language doc line on `fill`), 12 (execute; decision 8
settled), 18 (table `Packed` + store `PackedTable`), 23 (project; plan and operators read one lever), 35 (screen,
through operators' `call`/`inputs`). No live row is left with "on no listing". The PM's question on operators' fix 3
(inputs made before the kernel) is answered on the operators sheet 5s: row 36 itself is "every step made whole"; the
driving-keys figure is the driver choice inside an equijoin over made inputs; empty selects stop at the gate; views are
read in place. No hand-off on a row's path now costs it: the fill is per column (`dyn TableFill`, pooled), readers
are generic and `Copy`, the only per-row `dyn` left is project rows' `&mut dyn RowWriter`, as on the tip (language
decision 6, no row rests on it).
Aim 2, benchmarks: every bar cell keeps its tool (benchmarks section 7 table); A1, A3, A6 met; A2 open (below).
Aim 3: one lever per crate except row 23 (the subject column is computed by plan, applied by operators, owned by
project; the alternative is the tip's run-time plan walk inside project, which is slower and reads operators'
internals) and the tree (O1).

## Still open (not settled by this review)

Updated 28 Nov (owner: make it now; bead ryo-fmx3.1.13.23.4.105): every item below is now Made or Measured at the gate.
- Measured at the gate: `Tables::lend` and the packed reader, inside the whole-run image, +0.200% instructions or
  less on fastapi and dagster against build 139 (table decision 5; row 33 is `domain/tree`'s and outside it).
- Measured at the gate: row 18 for a file's own answers: lint's decoded findings no larger than the tip's packed answer
  rows (58,324,039 bytes retained) on dagster.
- Benchmarks A2: the rebuilt byte form must equal build 139's receipts; a mismatch re-takes them once as one recorded
  change (benchmarks decision 2: a rule, not a choice).
- Measured at the gate: an early stop inside a kernel outside its gate (select_kernel.rs band) holds when the select
  cells are no more than +0.5% CPU against build 139 (django select 16.73 s, row 43).
- Made: two requests over different roots that list the same file scan it twice, as today (execute 5s).
- Made: language decision 6 (`&mut dyn RowWriter` kept; measured at the gate on the warm and one-edit cells), symbols
  decision 3 (one dictionary; measured at the gate), describe item 3 (`RelationAnswer` and `Absence` fields written on
  the language listing). Corpus N3 (a directory-population proof) is a test on its sheet, not a choice.
- Choices left to a builder that remain: none. Made 28 Nov: project's jobs `lend` each packed input once and read it
  through `S::Reader` (project 5s); the cross-file threshold is the tip's, written on project api.txt (more than one
  worker, at least 128 works, more than one rule group, batch.rs:766). Everything else named in "Needs other sheets"
  has a line.
- Not done: a line-by-line trace of every call inside each crate (only the crate-boundary hand-offs of the three
  paths); the Tastemaker adapter's every call site. Subagents were blocked by a hook, so this was one serial pass.
