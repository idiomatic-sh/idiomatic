# execute: Technical Requirements

## Execute crate directory structure

Target package layout for the refactor. The proposed `tests/fixtures/django/scan.capture` stores the
inputs, expected results and capture metadata for the component replays in §9.1.

```text
idiomatic-sh-ryo-execute/
├── Cargo.toml
├── LICENSE
├── README.md
├── benches/
│   ├── performance.rs
│   ├── domain/
│   │   ├── carrying.rs
│   │   ├── completeness.rs
│   │   ├── crossing_origins.rs
│   │   ├── file_relations.rs
│   │   ├── scanning.rs
│   │   └── screening_pass.rs
│   └── inbound/
│       └── use_cases/
│           └── scan.rs
├── src/
│   ├── cases.rs
│   ├── domain.rs
│   ├── inbound.rs
│   ├── lib.rs
│   ├── domain/
│   │   ├── carrying.rs
│   │   ├── completeness.rs
│   │   ├── crossing_origins.rs
│   │   ├── file_relations.rs
│   │   ├── scanning.rs
│   │   ├── screening_pass.rs
│   │   ├── carrying/
│   │   │   ├── interface.rs
│   │   │   ├── service.rs
│   │   │   └── service_test.rs
│   │   ├── completeness/
│   │   │   ├── interface.rs
│   │   │   ├── relation_read.rs
│   │   │   ├── service.rs
│   │   │   ├── service_test.rs
│   │   │   └── relation_read/
│   │   │       ├── value.rs
│   │   │       └── value_test.rs
│   │   ├── crossing_origins/
│   │   │   ├── interface.rs
│   │   │   ├── service.rs
│   │   │   └── service_test.rs
│   │   ├── file_relations/
│   │   │   ├── interface.rs
│   │   │   ├── service.rs
│   │   │   └── service_test.rs
│   │   ├── scanning/
│   │   │   ├── answer_words.rs
│   │   │   ├── constants.rs
│   │   │   ├── errors.rs
│   │   │   ├── file_answers.rs
│   │   │   ├── file_columns.rs
│   │   │   ├── file_inputs.rs
│   │   │   ├── interface.rs
│   │   │   ├── scan_scratch.rs
│   │   │   ├── service.rs
│   │   │   ├── service_test.rs
│   │   │   ├── types.rs
│   │   │   ├── answer_words/
│   │   │   │   └── value.rs
│   │   │   ├── file_answers/
│   │   │   │   ├── value.rs
│   │   │   │   └── value_test.rs
│   │   │   ├── file_columns/
│   │   │   │   └── value.rs
│   │   │   ├── file_inputs/
│   │   │   │   ├── value.rs
│   │   │   │   └── value_test.rs
│   │   │   └── scan_scratch/
│   │   │       ├── value.rs
│   │   │       └── value_test.rs
│   │   └── screening_pass/
│   │       ├── interface.rs
│   │       ├── service.rs
│   │       └── service_test.rs
│   └── inbound/
│       ├── use_cases.rs
│       └── use_cases/
│           ├── scan.rs
│           └── scan/
│               ├── acceptance.feature
│               ├── acceptance.rs
│               ├── errors.rs
│               ├── interface.rs
│               ├── types.rs
│               ├── use_case.rs
│               ├── use_case_test.rs
│               └── use_case_test/
│                   ├── boundary.rs
│                   ├── combined.rs
│                   ├── compiled_rules.rs
│                   ├── completion.rs
│                   ├── file_analysis.rs
│                   ├── file_intents.rs
│                   ├── file_pass.rs
│                   ├── file_run.rs
│                   ├── mode_order.rs
│                   ├── preflight.rs
│                   ├── publication.rs
│                   ├── refusal_order.rs
│                   ├── request.rs
│                   ├── resources.rs
│                   ├── scheduler.rs
│                   ├── seams.rs
│                   ├── shared_walk.rs
│                   ├── submission.rs
│                   ├── union_rows.rs
│                   ├── boundary/
│                   │   └── test.rs
│                   ├── combined/
│                   │   └── test.rs
│                   ├── compiled_rules/
│                   │   └── test.rs
│                   ├── completion/
│                   │   └── test.rs
│                   ├── file_analysis/
│                   │   └── test.rs
│                   ├── file_intents/
│                   │   └── test.rs
│                   ├── file_pass/
│                   │   └── test.rs
│                   ├── file_run/
│                   │   └── test.rs
│                   ├── mode_order/
│                   │   └── test.rs
│                   ├── preflight/
│                   │   └── test.rs
│                   ├── publication/
│                   │   └── test.rs
│                   ├── refusal_order/
│                   │   └── test.rs
│                   ├── request/
│                   │   └── test.rs
│                   ├── resources/
│                   │   └── test.rs
│                   ├── scheduler/
│                   │   └── test.rs
│                   ├── seams/
│                   │   └── test.rs
│                   ├── shared_walk/
│                   │   └── test.rs
│                   ├── submission/
│                   │   └── test.rs
│                   └── union_rows/
│                       └── test.rs
└── tests/
    ├── allocations.rs
    ├── bdd.rs
    ├── crossings.rs
    ├── points.rs
    ├── worker.rs
    ├── fixtures/
    │   └── django/
    │       └── scan.capture
    └── support/
        └── mocks.rs
```

### Execute test placement audit for review

The [test inventory](tests.tsv) names 185 cases. Of 181 source-owned cases, 151 are Rust scan use-case cases, 11 are scenarios in the scan acceptance feature, 17 belong to scanning, one to completeness and one to screening pass. Four cases use package test targets. The following proposal applies to execute and preserves those case IDs.

| Owner and access | Proposed placement |
| --- | --- |
| Public scan use case, crossing counts and worker substitution | `tests/suites/inbound/use_cases/scan/contract.rs` holds `scan_crossings_equal_the_cells_read` and `replacement_owns_its_worker`. Register both as ordinary libtest cases. |
| Public scan use case, point accounting | `tests/suites/inbound/use_cases/scan/points.rs` holds `execute_enters_every_point`. It checks every expected enter, leave and outcome, independently of elapsed time. |
| Public scan use case, heap | `tests/suites/inbound/use_cases/scan/allocations.rs` holds `scan_allocates_nothing_per_cell`. The dedicated allocator target owns the DHAT process. |
| Scan orchestration and native BDD | Keep private Rust cases under the owning `use_case_test` module. Keep the 11 named scenarios, steps and `tests/bdd.rs` in their native acceptance harness. |
| Private domain services | Keep module tests beside `carrying`, `completeness`, `crossing_origins`, `file_relations`, `scanning` and `screening_pass`. An independently justified public service contract would use `tests/suites/domain/<service>/contract.rs`. |

A domain crate can use a subject such as `tests/suites/row_lookup/` because its source assigns one service owner to that subject. A nu-hex crate can have both an inbound use case and a domain service for the same subject. Keeping the source role in the path identifies which implementation the test drives. Execute has seven independently replayable implementations, one use case and the six services above. Section 9.1 maps all seven. Replays that reach private constructors, methods or outputs compile into the optimized library harness under `#[cfg(test)]`.

The [move inventory](moves.tsv) and [sheet](sheet.md) specify the local doubles. A recording `CrossFileSink` and `HostTables` collect calls, and fixed `ProjectTables` supplies answers. `CrossingRun` counts the real trait calls made by the production scan, `LocalOff` removes observation for the allocation proof, `PointRecorder` checks point events and `ScriptedWorker` tests worker ownership. Keep each double local to its consumers. The checked real-project input and expected outputs belong under `tests/fixtures/`.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.14 | the spec work for this crate (this page, the sheet and listing cleaned) | open |
| ryo-fmx3.1.13.23.5.13 | the crate's build (brief.md) | open |

## 1. Purpose

execute owns one file's scan: it takes one source file and the rules enabled for it, runs the rules that could match,
and hands back that file's findings in one go, with what the file carries to the cross-file phase. Build 139 did this in
one 790-line, 17-parameter function (`visit` in the executor's check_session.rs) that also prepared rules, screened
them, wrote cross-file state and read files from disk. The crate keeps only "run one file" so each of those other jobs
lives in the crate that owns it.

## 2. Scope

| In | Out |
|---|---|
| Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables. | programs implements binding |
| per file: its demand once per rule selection, screening, filling facts (whole, up front or on first read, at most once), running the surviving rules, publishing answers (`scan`) | deciding which rules can answer (application/screen, which it calls) |
| packing what crosses to the cross-file phase and handing it, with each cut rule's part, to `CrossFileSink` | running the cross-file phase (application/project) |
| per-file counts (ScanResult.counters) | what an operator means (domain/operators, which it calls) |
| | spreading files over workers (inbound/lint, outbound/scheduler) |
| | reading bytes from disk (outbound/corpus); keeping anything between runs (outbound/cache) |

## 3. Definitions

| Term | Meaning |
|---|---|
| worker | one thread of the scan; owns a seeded dictionary per compatible load, the host buffers `open` makes and, per compatible load and target, one bound program set with its own file buffers; all its stores draw on the thread's one column pool |
| store (`Store`) | a worker's tables, made from the injected `StoreFactory` on the worker's thread (by `open` for the host tables, at open for each active graph for its buffers), never handed out |
| scratch (`ScanScratch`) | the worker's state between files; made by `open`, ended by `close` on the same thread |
| enabled rules | the rules lint enables for one file, each with its syntax gate, row keeping and request place, under the number of their selection |
| job's rules (`JobRules`) | the rules the files lint gave one job select (build 139's `needed`); open uses only their host payloads |
| rule selection (`SelectionNumber`) | Cache Common demands by SelectionNumber. Discard each Individual demand at file end. |
| the fill | each relation a file's rules read is filled whole, at most once per file: before the checks screen when the language's fills are not complete, or when the screen asks it first, the language never answers it or it is a node table; otherwise on its first read by a step or the screen (build 139's check_session.rs:1209-1219, `packet.rs:210`, `:251`) |
| carried block | one packed table of rows a cut rule's step sends to the cross-file phase, numbered by `CarriedBlock` within one file's hand-over; eligible unrestricted crossings share one |
| hand-over key | a cut rule's part of one file is keyed by the file, the canonical binding (`BindingPlace`) and its request (`RequestPlace`), and names its blocks in the order of its cut's crossings (build 139's `world.frontiers[slot]`) |
| partial read | a relation read only in part, carried with every answer that depends on it (`PartialRead`) |
| packed answer rows (`S::Answers`) | the store's compact form of a rule's kept rows, made once per rule per file |
| lend | passing the worker's dictionary or a store writer into one call, never kept |
| the kit | the injected measuring adapter `I: Instruments`; `InstrumentsOff` in product and gate images |
| build 139 | the reference build, commit 2a207464c |
| M1, M8, M12, M14, M15, M16 | build 139 mechanisms the crate keeps (mechanisms.md; section 8); M18 is superseded |
| G1, G2, G3, G4 | gate cells of gate-nocopy.md: instructions, peak memory, allocator calls, no counting symbols in images |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, measure | rustc-hash =2.1.3 | inbound/lint (`share`, `open`, `scan`, `close`); application/project (publication and packed transfer); edges/cli and edges/sdk build it | `share`: call; `open`, `close`: worker; `scan`: file version |

`plan` is imported for the cut's `Crossing` and `NodeDemand` (`StepCount` is operators'); `tree` only for the reused
`FileTree` and `Locate`. Privately the crate implements `ryo_operators::PlanInputs`, `ryo_operators::Resources` and
the private screen view. FileInputs implements PlanInputs and ScreenFile. FileResources owns the mutable run dictionary.
The driver lends it to fill.
The composition root supplies generic Catalog, Terms and Locate through new.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Scans one file version, so a request's rules run over each file once and its answers are handed up once.
pub trait ScanUseCase: ScanWorkers + Send + Sync {
    /// Append outcomes in enabled-binding order and send each frontier within the file visit. Return counts on all paths.
    fn scan<'s, X: CrossFileSink<Self::Store>>(&'s self, file: ScanFile<'_>, scratch: &mut Self::Scratch<'s>, findings: &mut FileAnswers<Self::Store>, cross_file: &mut X) -> ScanResult;
}

/// The worker handle of the scan, so set-up happens once per call and once per worker, never per file.
pub trait ScanWorkers {
    /// The worker's store type, fixed by the injected factory; static, so the hot path makes no indirect call.
    type Store: Tables;
    /// Concrete mutable placement cache retained on this worker.
    type Locate: Locate + Clone + Send + Sync;
    /// What every worker of one call reads; `Sync`, so it is shared across workers.
    type Shared<'p>: Sync;
    /// Keeps the implementation's own per-worker state between file visits.
    type Scratch<'s>: WorkerState where Self: 's;
    /// Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target.
    fn share<'p>(&self, inputs: ScanInputs<'p>) -> Self::Shared<'p>;
    /// Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables.
    fn open<'s, 'p>(&'s self, shared: &'s Self::Shared<'p>, share: WorkerShare, rules: JobRules<'s>) -> Self::Scratch<'s>;
}

/// A generic worker caller observes its setup counters and closes it on the opening thread.
pub trait WorkerState {
    /// Observes preparation costs once after open.
    fn open_counters(&self) -> OpenCounters;
    /// Releases this worker's state after its last file.
    fn close(self);
}
/// The production scan uses its existing thread-local scratch for WorkerState.
impl<'p, S: Tables, L: Locate> ScanScratch<'p, S, L> {
    /// Ends the worker on the thread that opened it and gives the pool's share back.
    pub fn close(self);
    /// The worker's counters build 139 printed per worker.
    pub fn open_counters(&self) -> OpenCounters;
}
impl<S: Tables> FileAnswers<S> {
    /// Drops every outcome of the previous file, so the value is reused per worker.
    pub fn clear(&mut self);
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Screens enabled bindings once per file. Replacements may return Run for each binding.
pub trait ScreeningPass<S: Tables, L: Locate>: Send + Sync {
    /// Screens one file with the language's `lend` of it, in the worker's scratch, and returns what survived. Called once per file by `scan`, inside the lend (build 139's screens and fill run inside the `visit` callback, check_session.rs:1095-1286).
    fn pass<F: FactSource>(&self, file: &ScanFile<'_>, lend: FileLend<'_, '_, F>, scratch: &mut ScanScratch<'_, S, L>) -> ScreenedFile;
}

/// What the language lends of one file for the length of its callback, so the screen and the fill read that lend.
pub enum FileLend<'l, 'a, F: FactSource> {
    /// The language's numbered file (tree, facts, file words) and its per-file symbols, lent inside `TypedReader::visit`.
    Lent { file: &'l mut NumberedFile<'a, F>, symbols: &'l mut Symbols },
    /// No language lends the file (unclaimed, or its read failed): the screen reads the scratch's empty tree, as build 139's `consume(None)`.
    NotLent,
}

/// Selects the permanent provider ordinal and opens a worker from its original concrete walk.
pub trait WholeFileOpeners<E: ScanEnv> {
    /// Retains the reader and service for successive file deliveries in this job.
    fn open<'s>(&'s self, number: LanguageNumber, scan: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<ScanUseCaseImpl<E> as ScanWorkers>::Store, E::Locate> + 's>;
}
/// Dispatches once per file so the actual provider can render the entire step statically.
pub trait WholeFileWorker<S: Tables, L: Locate> {
    /// Consumes the scoped task using this worker's reader.
    fn scan(&mut self, file: WorkerFile<'_, '_, S, L>) -> ScanResult;
}
/// Borrows one delivery's arguments and job state until the visit returns.
pub struct WorkerFile<'a, 's, S: Tables, L: Locate> { /* private */ }
impl<'a, 's, S: Tables, L: Locate> WorkerFile<'a, 's, S, L> {
    /// Runs the normal file body with the concrete reader and the services injected at construction.
    pub fn visit_with<E: ScanEnv<Locate = L>, R: TypedReader>(self, scan: &ScanUseCaseImpl<E>, reader: &mut R) -> ScanResult
    where E::Stores: StoreFactory<Store = S>;
}

/// A file's share of the cross-file data, so project builds that data once. Implemented by project.
pub trait ProjectTables: Sync {
    /// Requests notes before the visit when an active part requires them.
    fn reads_in_visit(&self) -> NoteRequest;
    /// Writes a precollected witness for checks; Unavailable discards tentative rows.
    fn witness(&self, part: Relation, path: SourcePath<'_>, file: FileId, words: &mut Dictionary, output: &mut dyn TableFill) -> WitnessAvailability;
    /// Fill each live selected layout once per file using its path, observer and notes. Reuse its tables only for matching bindings.
    fn file_tables(&self, file: FileId, path: SourcePath<'_>, observe: &dyn FileProject, notes: &Bytes, language: FileLanguage, wanted: &[Relation], words: &mut Dictionary, fills: &mut [&mut dyn TableFill]) -> Result<ProjectFileRead, FileRefusal>;
}

/// Whether the stored part can decide a pre-screen witness.
pub enum WitnessAvailability {
    /// All rows are available, including a known empty part.
    Known,
    /// The part needs the later visit; discard any tentative rows.
    Unavailable,
}
/// Source identities borrowed only for the duration of one pack.
pub struct CarrySource<'a> {
    /// Decode source file numbers in this call's path order.
    pub paths: &'a [SourcePath<'a>],
    /// Resolve ordinary words in the dictionary that produced the block.
    pub symbols: &'a Dictionary,
    /// Match reserved reasons by canonical position for the source language.
    pub reserved: &'a [TextId],
    /// Identify the source's absent word before looking up its spelling.
    pub absent: AbsentWord,
    /// Select the destination reason vocabulary; unclaimed has none.
    pub language: FileLanguage,
}
/// Receives packed contributions in transfer numbering for the shard.
pub trait CrossFileSink<S: Tables> {
    /// Consume one source's lazy tables in order, publishing each completed block before polling again.
    fn carry<'t>(&mut self, source: CarrySource<'_>, buffers: &mut FileBuffers<S>, file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, S::Table>>) -> Result<(), TableError>
    where S::Table: 't;
    /// One cut rule's part of `file`, keyed by `rule` and `request`; called once per enabled cut rule, after the blocks it names (build 139's `world.frontiers[slot]` and the slot's answer).
    fn frontier(&mut self, file: FileId, binding: BindingPlace, request: RequestPlace, part: CutFrontier<'_>);
    /// The project notes `language` wrote for `file`; called when `ScanFile.project` is `Wanted` and a language claims the file, even when no rule runs on it.
    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes);
    /// `file`'s text, when `ScanFile.project` names it a manifest and it was read.
    fn manifest(&mut self, file: FileId, text: ManifestText);
}

/// One distinct crossing for this source; its table and selected columns are borrowed.
pub struct CarryTable<'t, T> {
    pub block: CarriedBlock,
    pub table: &'t T,
    pub retained: &'t [ColumnNumber],
}

/// A carried block's number within one file's hand-over.
pub struct CarriedBlock(u32);
/// What one input of a cut rule reads in one file.
pub enum CarriedInput {
    /// The packed block sent with that number.
    Block(CarriedBlock),
    /// No row: the input is absent for this file (build 139's shared empty block).
    Empty,
}
/// One cut rule's part of one file.
pub enum CutFrontier<'a> {
    /// The rule ran: one input per crossing of its cut, in order, with the partial reads its answer depends on.
    Rows { inputs: &'a [CarriedInput], partial: &'a [PartialRead] },
    /// Proved to give no row in this file (the screen excluded it, or every input was empty), with its partial reads.
    Empty { partial: &'a [PartialRead] },
    /// Not run: the rule needs accepted syntax and the file's was rejected.
    SyntaxRejected,
    /// The rule could not run in this file.
    Refused(&'a FileRefusal),
}

/// Each request's host tables as cells, so `open` writes them into the worker's store. Implemented by lint.
pub trait HostTables: Sync {
    /// The declared host relations, in order.
    fn shapes(&self) -> &[Shape];
    /// Writes one host relation's rows into the lent writer, numbering text in the lent dictionary.
    fn fill(&self, relation: HostedNumber, words: &mut Dictionary, fill: &mut dyn TableFill) -> Result<(), FileRefusal>;
}

/// A relation read only in part, carried with every answer that depends on it, so nothing partial passes as whole; `Clone`, so project's hand-over keeps a file's partials past the sink call.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PartialRead {
    /// The relation read in part: a catalog relation or a named (declared) one.
    pub relation: PartialRelation,
    /// Why it was read in part.
    pub cause: PartialCause,
    /// What is missing from it.
    pub lacking: Missing,
}
/// The reason text of a partial read.
pub struct PartialCause { /* private */ }
/// Which relation a partial read is of, so lint words each as build 139 does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PartialRelation {
    /// A catalog relation; lint words it `<relation> is read only in part in <path>: <cause>` (build 139's `unknown_message`).
    Catalog(Relation),
    /// A named relation whose rows the language gave in part; lint gives its cause as it is (build 139's `named_partials`, check_session.rs:1514-1523).
    Named(RelationName),
}
/// What the screening pass hands back for one file; opaque.
pub struct ScreenedFile { /* private */ }
/// Carries the tentative disposition for one call-qualified binding.
pub struct ScreenedRule {
    /// Identifies the enabled binding across loads.
    pub binding: BindingPlace,
    /// Gives the pass result; a candidate requires scratch evidence produced by this pass.
    pub verdict: Verdict,
}
impl ScreenedFile {
    /// Preserves the input order for the scan driver.
    pub fn new(rules: Vec<ScreenedRule>) -> Self;
    /// Lends the ordered dispositions during commitment.
    pub(crate) fn rules(&self) -> &[ScreenedRule];
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// The scan's collaborators, named once by the edge (form B: more than three collaborators).
pub trait ScanEnv: Sized + Send + Sync {
    /// Opens the checked provider at the supplied ordinal for the job.
    type Openers: WholeFileOpeners<Self> + Send + Sync;
    /// The store factory; `open` makes each worker's store from it.
    type Stores: StoreFactory + Send;
    /// The screening pass.
    type ScreeningPass: ScreeningPass<<Self::Stores as StoreFactory>::Store, Self::Locate>;
    /// The operators' run over the worker's store.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Programs' binder, called by share before spread.
    type Bind: Bind;
    /// Screen's preparer, called by share before spread.
    type PrepareScreens: PrepareScreensUseCase;
    /// Supplies relation extent and tree access decisions for the active reader.
    type Catalog: Catalog + Send + Sync;
    /// Converts relation terms through the implementation supplied by the edge.
    type Terms: Terms + Send + Sync;
    /// Tree's locate, for the places of rows found while the tree is lent; `open` clones one into each scratch, since its calls take `&mut self`.
    type Locate: Locate + Clone + Send + Sync;
    /// The measuring kit (`InstrumentsOff` in default and gate builds).
    type Instruments: Instruments;
}
impl<E: ScanEnv> ScanUseCaseImpl<E> {
    /// Builds the scan from its ten collaborators. Called once by the edge that composes the crate.
    pub fn new(pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind, prepare: E::PrepareScreens, locate: E::Locate, catalog: E::Catalog, terms: E::Terms, openers: E::Openers, kit: E::Instruments) -> Self;
}
/// Names the foreign screen and measuring adapter supplied by the composing edge.
pub trait ScreeningPassEnv: Send + Sync {
    /// Screens the active bindings before and after the fill.
    type Screen: ScreenUseCase;
    /// Measures the pass at file scope.
    type Instruments: Instruments;
}
impl<E: ScreeningPassEnv> ScreeningPassService<E> {
    /// Builds the crate's own screening pass over screen's `ScreenUseCase` and the kit.
    pub fn new(screen: E::Screen, kit: E::Instruments) -> Self;
}
```

### 5.4 Key types

```rust
/// One program set and its synchronized per-target requirements.
pub struct ScanLoad<'p> {
    /// Prepared rules of this load.
    pub programs: &'p Programs,
    /// Cache retained by lint alongside these programs.
    pub requirements: &'p ScreenRequirements,
}
/// One canonical binding. BindingPlace indexes the call-wide binding list.
pub struct ScanBinding {
    /// Selects the declaration set.
    pub load: Count,
    /// Ordinal within that set.
    pub rule: RuleOrdinal,
    /// Selects the ordinary or file-slice admission.
    pub slice: BindingSlice,
    /// Supplied tables referenced by the binding.
    pub hosted: Box<[HostSource]>,
    /// Population for project reads in this binding.
    pub layout: BindingLayout,
    /// Maps each supplied lowered base to its actual host or layout alias.
    pub given: Box<[GivenBase]>,
}
/// Identifies one supplied table even when two providers use the same local number.
pub struct HostSource {
    /// Index into ScanInputs.hosted.
    pub supplier: Count,
    /// Number in that supplier.
    pub table: HostedNumber,
}
/// Population address for this binding.
pub enum BindingLayout {
    /// Evaluate with no population.
    NoneNeeded,
    /// Index into ScanFile.project_tables.
    Selected(Count),
}
/// Canonical place reused by file selections and handovers.
pub struct BindingPlace(pub Count);
/// Demand lifetime for the selected bindings.
pub enum Selection {
    /// Stable identity reused across files.
    Common(SelectionNumber),
    /// Addressed separately for this one file.
    Individual,
}
/// Counts survive any error after the visit begins.
pub struct ScanResult {
    /// Accumulated work even for a refused file.
    pub counters: ScanCounters,
    /// File-wide completion or failure.
    pub status: Result<(), ScanError>,
}
/// Outcome of consulting one selected layout in the current visit.
pub struct ProjectFileRead {
    /// Partial reads attributed to this layout.
    pub partial: Vec<PartialRead>,
    /// One for an actual successful in-visit read; zero for a slice.
    pub visit_projects: Count,
}
```

```rust
/// What one call scans, handed once to `share`.
pub struct ScanInputs<'p> {
    /// Each declaration set and its own requirement cache.
    pub loads: &'p [ScanLoad<'p>],
    /// Canonical qualified bindings indexed by BindingPlace.
    pub bindings: &'p [ScanBinding],
    /// The languages of the run, in `LanguageNumber` order.
    pub languages: &'p [ScanLanguage<'p>],
    /// Claimed targets and the unclaimed target, each with its own scheduled places.
    pub targets: &'p [ScanTarget<'p>],
    /// The run's paths; a hosted File cell is numbered by its path's place here.
    pub paths: &'p [SourcePath<'p>],
    /// Each request's host tables.
    pub hosted: &'p [&'p dyn HostTables],
}

/// The scheduled bindings that share prepares for one language target.
pub struct ScanTarget<'p> {
    /// Selects the claimed language or the unclaimed group.
    pub language: FileLanguage,
    /// Places in the canonical binding list needed by this target across jobs.
    pub bindings: &'p [BindingPlace],
}

/// One language of the run.
pub struct ScanLanguage<'p> {
    /// The language's connection.
    pub connection: &'p LanguageConnection,
    /// The language as programs linked it.
    pub linked: &'p LinkedLanguage,
    /// What the language tells the screen.
    pub screen: &'p ScreenLanguage<'p>,
}

/// One file version to scan; every part is always handed, a part the file does not need is not called.
pub struct ScanFile<'f> {
    /// The run's id of the file.
    pub file: FileId,
    /// The file's path.
    pub path: SourcePath<'f>,
    /// Which language claims the file.
    pub language: FileLanguage,
    /// The corpus's read of the file: its version (bytes and permission) or why it could not be read.
    pub read: Result<&'f FileVersion, &'f CorpusError>,
    /// The rules enabled for this file.
    pub rules: EnabledRules<'f>,
    /// Whether the request named the file's language or it was detected from the path (build 139's `reader.explicit`).
    pub naming: LanguageNaming,
    /// The repository view (inbound/lint implements `FileProject`, privately), called only by a language that reads the repository.
    pub observe: &'f dyn FileProject,
    /// The file's share of the cross-file data, called only for project relations.
    pub project_tables: &'f [&'f dyn ProjectTables],
    /// Whether the cross-file phase wants this file's notes and manifest (build 139's project slots of the file, not yet given).
    pub project: ProjectNotes,
    /// Independent metadata result retained even on content failure.
    pub executable: Result<ExecutablePermission, &'f InputReadFailure>,
    /// Roots an executable metadata diagnostic at the observed path.
    pub root: &'f RootPath,
}

/// Whether a file's project notes and manifest go to `CrossFileSink`.
pub enum ProjectNotes {
    /// Ask the language for the notes and send them, and the manifest when `manifest` says so.
    Wanted { manifest: ManifestRole },
    /// Send neither; the notes are still asked when a rule reads a project relation in this file.
    Unwanted,
}
/// Whether the file is a manifest the project reads (lint matches its name against the languages' manifest names).
pub enum ManifestRole {
    /// Its text goes to `CrossFileSink::manifest`.
    Manifest,
    /// It is not a manifest.
    NotManifest,
}

/// Which language claims a file.
pub enum FileLanguage {
    /// A language, by its place among the linked ones (language's `LanguageNumber`; `ScanInputs.languages` is in that order).
    Claimed(LanguageNumber),
    /// No language: only path and host rules run.
    Unclaimed,
}
/// The rules lint enables for one file, under their selection's number.
pub struct EnabledRules<'f> {
    /// Cache Common demands by SelectionNumber. Discard each Individual demand at file end.
    pub selection: Selection,
    /// The rules, in the order the outcomes answer them.
    pub rules: &'f [EnabledRule],
}
/// One distinct rule selection of the call, numbered by lint.
pub struct SelectionNumber(u32);
/// The rules the files of one job select, handed to `open` (build 139's `needed`); open uses only their host payloads.
pub struct JobRules<'j>(pub &'j [BindingPlace]);

/// One rule enabled for one file, with its own properties set at load (data, not switches).
pub struct EnabledRule {
    /// The rule.
    pub binding: BindingPlace,
    /// Whether it runs on a file whose syntax was rejected.
    pub syntax: SyntaxGate,
    /// Whether it keeps every row or one per key.
    pub rows: RowKeeping,
    /// Which request it answers.
    pub request: RequestPlace,
}
/// Whether a rule runs on rejected syntax.
pub enum SyntaxGate {
    /// Only on accepted syntax.
    AcceptedOnly,
    /// On any syntax.
    AnySyntax,
}
/// How many rows a rule keeps.
pub enum RowKeeping {
    /// Every row.
    EveryRow,
    /// One row per key.
    OnePerKey,
}
/// A request's place in the call.
pub struct RequestPlace(u32);

/// One file's findings: one outcome per enabled rule, the file's own findings only.
pub struct FileAnswers<S: Tables> {
    /// The outcomes: `scan` appends one per enabled rule, outcome i answering `ScanFile.rules.rules[i]` (a rule may be enabled twice under two requests); a cut rule's answer is project's, and lint reads it there.
    pub rules: Vec<RuleOutcome<S>>,
}
/// One rule's outcome on one file.
pub struct RuleOutcome<S: Tables> {
    /// The rule.
    pub binding: BindingPlace,
    /// Its answer.
    pub answer: RuleAnswer<S>,
}
/// A rule's answer on one file.
pub enum RuleAnswer<S: Tables> {
    /// No rows, with the partial reads the emptiness depends on.
    Empty { partial: Vec<PartialRead> },
    /// The store's packed answer rows, made once per rule per file, the worker's answer words their Symbol and path cells name, and their partial reads.
    Rows { rows: S::Answers, words: AnswerWords, partial: Vec<PartialRead> },
    /// The rule could not answer in this file.
    Refused(FileRefusal),
    /// Not run: the rule needs accepted syntax and the file's was rejected (build 139's `rejected_syntax`; lint's `SkipReason::SyntaxRejected`).
    SyntaxRejected,
}

/// The worker's answer words (build 139's `Arc<RwLock<Words>>`, answer.rs:16-58): texts and paths of all admitted candidates; shared, so cloning it is a reference-count bump.
pub struct AnswerWords { /* private */ }
impl AnswerWords {
    /// Reads the words under one lock, held for a decoding loop, never per cell.
    pub fn read(&self) -> AnswerWordsRead<'_>;
    /// The empty words of one run (build 139's `run.answer_words.get_or_insert_with(Default::default)`, answer.rs:51-54); every answer that run types shares them.
    pub fn new() -> AnswerWords;
}
/// Publishes the bound result using the run that materialized it.
pub struct AnswerTable<S: Tables> {
    /// Ties the answer representation to the backend without holding a store.
    backend: core::marker::PhantomData<fn() -> S>,
}
impl<S: Tables> AnswerTable<S> {
    /// Resolves the bound node and types each admitted candidate before duplicate selection.
    pub fn publish<L: Lookup>(words: &AnswerWords, buffers: &mut FileBuffers<S>, plan: &PreparedProgram, emit: AnswerEmit<'_>, absent: AbsentWord, source: &L, paths: &[SourcePath<'_>], place: impl FnMut(RowNumber) -> Result<AnswerPlace, FileRefusal>) -> Result<S::Answers, FileRefusal>;
}
/// Carries the binding and row policy for one materialized emit.
pub struct AnswerEmit<'e> {
    /// The admitted emit identifies its node and identity in this graph.
    pub bound: &'e BoundEmit,
    /// Every row, or one per subject and key.
    pub rows: RowKeeping,
    /// Which subjects' files are kept.
    pub admitted: AdmittedFiles<'e>,
    /// Where a node cell's file comes from.
    pub origin: NodeOrigin,
}
/// Which subjects' files a publish keeps (build 139's `admit`).
pub enum AdmittedFiles<'e> {
    /// Every row (the scan's own file).
    Every,
    /// Reject null File/Node; tests other File/Node subjects for membership; admit every other kind.
    Listed(&'e [FileId]),
}
/// Where a node cell's file comes from (build 139's `file: Option<usize>`).
pub enum NodeOrigin {
    /// The visited file.
    File(FileId),
    /// The cell's own file part; the rows of a step across files then leave in the order of their values (session.rs:537-540).
    InCell,
}
/// A kept row's line and column; build 139's unplaced `(0, 0)` is `Line(0)`, `LineColumn(0)`.
pub struct AnswerPlace {
    /// The line.
    pub line: Line,
    /// The column.
    pub column: LineColumn,
}
/// The answer words under their read lock.
pub struct AnswerWordsRead<'w> { /* private */ }
impl AnswerWordsRead<'_> {
    /// The text a Symbol cell of an answer row names.
    pub fn text(&self, cell: CellWord) -> AnswerWord;
    /// The path a File cell of an answer row names.
    pub fn path(&self, cell: CellWord) -> AnswerWord;
}
/// One answer word.
pub enum AnswerWord {
    /// The text or path.
    Known(AnswerText),
    /// No word under that cell (a cell typed in no row).
    Unknown,
}
/// The text of one answer word.
pub struct AnswerText { /* private */ }

/// One file's counts, summed by lint under build 139's names.
pub struct ScanCounters {
    /// 1 when the language lent the file (build 139's `Clock.files`, check_session.rs:1114, printed in its counts).
    pub files_lent: Count,
    /// Rules skipped: by the screen, or for rejected syntax.
    pub skipped: RuleCount,
    /// Rules the screen answered.
    pub certified: RuleCount,
    /// Rules evaluated.
    pub evaluated: RuleCount,
    /// Answered rules (evaluated or answered by the screen) that found rows.
    pub productive: RuleCount,
    /// Answered rules (evaluated or answered by the screen) that found none.
    pub empty: RuleCount,
    /// Rules refused.
    pub refused: RuleCount,
    /// Operator step runs in this file (the `ryo::node_counters` `runs` field).
    pub step_runs: StepCount,
    /// Plan nodes made for the first time in this worker during this file (build 139's `exec.made` marks, kept across a visit's files; the `nodes` field).
    pub nodes_made: StepCount,
    /// (rule, file) pairs the checks screen judged (build 139's `exact_inputs[0]`, printed as `distinct_pairs`).
    pub distinct_pairs: Count,
    /// Literal positions the checks screen scanned.
    pub literal_positions: Count,
    /// Count successful in-visit layout reads once per distinct layout. Slice-only reads add zero.
    pub visit_projects: Count,
}
/// One worker's counters.
pub struct OpenCounters {
    /// Requirement bindings made.
    pub requirement_bindings: Count,
    /// Requirement programs made.
    pub requirement_programs: Count,
}
/// A number of rules.
pub struct RuleCount(u64);

/// Why a file could not be scanned at all.
pub enum ScanError {
    /// The file was not delivered.
    NotDelivered,
    /// The language's walk failed.
    Walk(WalkError),
    /// A project table was refused.
    ProjectTables(FileRefusal),
}
/// Why one rule could not answer in one file.
pub enum FileRefusal {
    /// The measured resident size exceeds the budget. Preserve a failed measurement separately with its original text.
    OverBudget,
    /// A fill did not complete.
    IncompleteFill,
    /// An operator failed.
    Operator(OperatorFault),
    /// The provider of a relation broke its contract.
    Provider { language: LanguageName, relation: RelationName, fault: ProviderFault },
    /// Original UTF-8, source-origin or file lookup diagnostic from answer conversion.
    Answer(ToolMessage),
    /// Width or column length failed validation for this specific relation.
    Fill { relation: RelationName, error: TableError },
    /// A relation could not be read.
    Relation { relation: RelationName, cause: PartialCause },
    /// The rule could not be bound for the file's language (programs' `BoundPrograms::reads` refusal).
    Unbound(BindingRefusal),
    /// A project read of the file failed, with the project's text (build 139's "<path> is not in the project inventory", the language's project error, "unrequested project relation <name>").
    Project(ProjectRefusal),
    /// The store refused a table: a carried block or a store operation (build 139's `fill_into`, `World::carry` and `typed` errors).
    Table(TableError),
}
/// A binding refusal's sentence: programs' `RuleRefusal` rendered once per worker by its `Display`, byte for byte.
pub struct BindingRefusal { /* private */ }
/// A project read's failure text, as build 139 answers it to every rule of the file.
pub struct ProjectRefusal { /* private */ }
/// How a provider broke its contract.
pub enum ProviderFault {
    /// A File cell named a file other than the one visited.
    FileNotVisited,
    /// A node of another file was handed in.
    NodeOfAnotherFile,
    /// A node outside the table was handed in.
    NodeOutsideTable,
    /// A span outside the file was handed in.
    SpanOutsideFile,
}
```

The store type is fixed when the edge builds the use case, by the factory it injects; it stays a type, never a `dyn`
object, so the hot path makes no indirect call. The exact listing is api.txt.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-EXECUTE-1 | `scan` MUST read the file once and return all its findings in one value, with no callback per found row; what the cross-file phase needs MUST go to `CrossFileSink` during the same read. | test `scan_crosses_the_language_once_per_file` |
| REQ-EXECUTE-2 | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables. A worker MUST reuse its evaluator per plan. Cache Common demands by SelectionNumber. Discard each Individual demand at file end. | owner_prepares_each_compatible_group_once; upgrades.md §§2.4, 4.4 |
| REQ-EXECUTE-3 | Each relation the file's rules read MUST be filled whole, at most once per file: before the checks screen when the language's fills are not complete (`FactSource::fills_are_complete`), or when the screen asks it first, the language never answers it or it is a node table; every other one on its first read, never if unread; any partial recorded up front MUST prevent certification on the file. | tests `a_relation_is_filled_up_front_or_on_first_read_once`, `one_fill_serves_the_screen_and_the_steps_whichever_reads_first` |
| REQ-EXECUTE-4 | Memory MUST stay on its worker: every store of the worker is made on its thread from the injected factory, `close` ends them there, and no call hands a store in or out; callers write only through writers execute lends. | test `close_returns_the_pool_on_the_worker`; check-di.py |
| REQ-EXECUTE-5 | Nothing MUST be optional: every input is always handed; a part a file does not need is simply not called. | listing check "nothing is optional" |
| REQ-EXECUTE-6 | The crate MUST touch nothing outside: no disk read, no cross-file state, no kept cache, no thread. | Tastemaker `io-at-boundary` |

## 7. Behaviour

```gherkin
Feature: workers

  Scenario: owner preparation across homogeneous jobs
    Given two worker jobs for a compatible load and language
    When share prepares their admitted roots before spread
    Then both workers borrow the same bound plan and screens
    And open seeds each worker and fills only its referenced host sources
    And skipped emits prepare no answer shapes

  Scenario: close ends the store on the worker
    Given an open scratch
    When lint calls close on the same thread
    Then the pool's share is given back

Feature: scan one file

  Scenario: one file in, one answer out
    Given an open scratch and a file with its enabled rules
    When lint calls scan
    Then the language is asked once when runnable or project work needs the visit
    And an empty or all-refused file without project work keeps its refusals and makes no lend
    And FileAnswers holds one outcome per enabled rule
    And ScanCounters counts skipped, certified, evaluated, productive, empty and refused rules

  Scenario: a rule that cannot be bound is refused in every file of its language
    Given a rule whose BoundPrograms::reads answers a RuleRefusal for the file's language
    When scan runs
    Then that rule's outcome is RuleAnswer::Refused(FileRefusal::Unbound) with the refusal's sentence byte for byte
    And the other rules answer normally

  Scenario: a rule that needs accepted syntax on rejected syntax
    Given a rule with SyntaxGate::AcceptedOnly and a file whose syntax was rejected
    When scan runs
    Then that rule's outcome is RuleAnswer::SyntaxRejected and it is counted as skipped
    And a cut rule of that kind sends CrossFileSink::frontier with CutFrontier::SyntaxRejected
    And a rule with SyntaxGate::AnySyntax runs

  Scenario: a relation is filled once, up front or on first read
    Given a language whose fills are complete and a relation both the screen and a step read
    When scan runs
    Then the relation is filled whole once, by whichever reads first
    And a relation the screen asks first, one the language never answers and a node table are filled before the checks screen
    And a relation no one reads is never filled
    And with a language whose fills are not complete every demanded relation is filled before the checks screen

  Scenario: a file's demand is made once per selection
    Given three files with one common selection and one individually addressed file
    When scan runs on each
    Then the common demand is reused twice and the individual demand discarded

  Scenario: what crosses is packed and sent
    Given two unrestricted cut rules with equal registered projections free of demands and tree filters
    When scan runs
    Then execute lends all distinct crossings for that source through one CrossFileSink::carry call
    And cross_file packs and publishes each yielded block before it requests the next one
    And each rule sends CrossFileSink::frontier with CutFrontier::Rows naming that block for that input
    And a cut rule the screen excludes sends CutFrontier::Empty

  Scenario: a file that cannot be read
    Given a ScanFile whose read is a CorpusError
    When scan runs
    Then the file is scanned as host-only, never a disk read
    And dependent reads carry the read cause except filesystem.read-failure and a present file's filesystem.file
    And filesystem.file is partial for a missing file
    And the cause is the host's text for Missing and Unreadable (build 139's ReadFailed.reason, check_session.rs:768, :834)
    And for Unstable "`<path>` changed while it was read" and for TooLarge "`<path>` is <size> bytes, more than the four-byte offsets of the engine can name" (build 139's corpus errors, core/outbound/corpus/errors.rs:15, :21)

  Scenario: a named relation read in part
    Given a language that gives a named relation's rows in part, with a reason
    When scan runs
    Then each rule reading it carries a PartialRead with PartialRelation::Named and that reason as its cause

  Scenario: a store refusal
    Given a fill whose filled answers a TableError
    When scan runs
    Then width and length refusals keep the relation and original error through Fill

  Scenario: the walk fails or delivers no file
    Given a language whose visit fails, or calls back other than once
    When scan runs
    Then scan returns ScanError::Walk or ScanError::NotDelivered and lint answers every enabled rule with it

  Scenario: a provider breaks its contract
    Given a named relation whose File cell names another file
    When scan runs
    Then the rules reading it answer FileRefusal::Provider with ProviderFault::FileNotVisited

  Scenario: rows kept per rule
    Given two rows of one rule with the same subject and key
    When the rule's RowKeeping is OnePerKey the answer keeps one, and when it is EveryRow it keeps both

  Scenario: an unclaimed file
    Given a file no language claims
    When scan runs
    Then no lend is asked, the screening pass gets FileLend::NotLent and only path and host rules run

  Scenario: an answered rule is published, not evaluated
    Given a rule the checks screen answers with located nodes and no partial read
    When scan runs
    Then its rows are published and counted certified, and Run::run is not called for it

  Scenario: notes and manifest go up when wanted
    Given a claimed file whose ScanFile.project is Wanted with ManifestRole::Manifest
    When scan runs, even with no rule enabled
    Then CrossFileSink::notes gets the writing language and its notes, and CrossFileSink::manifest the file's text
    And with ProjectNotes::Unwanted neither is called

  Scenario: a project relation is refused
    Given ProjectTables::file_tables answers FileRefusal::Project for a file not in its inventory
    When scan runs
    Then scan returns ScanError::ProjectTables with that refusal and its text
```

**Call preparation.** Lint supplies ScanLoad pairs, canonical bindings and ScanInputs.targets.
A BindingPlace resolves to the load,
rule, slice, actual HostSource pairs and BindingLayout. Assign a distinct BaseAlias to each distinct supplied table
or layout part in that load. Map the place to its per-load BindingNumber and pass WorkerRule records to Bind.
For each ScanTarget, partition only its BindingPlaces by load. Include a target for unclaimed files.
Seed each group from Programs::symbols(),
use Programs::absent_word(), reserve unknown reasons in canonical order and intern ordinary kind spellings by actual
kind code. Lend the same kind_words to Bind and Prepare.
Bind, then call prepare_screens(programs, requirements, bound, admitted, target, symbols) for admitted roots.
Freeze after both operations. Borrow BoundPrograms and Screens from FrozenScan for the call.

**Worker state.** A homogeneous job keeps its qualified places. Open clones the injected locator by value,
seeds from the frozen dictionary and takes its WorkerShare from active shards. One thread-local pool serves host
buffers and separate evaluator buffers per active plan, including unclaimed. Share completed matcher-free recipes
across workers. Keep each worker's 4096-slot tagged
text memo and first-ask records across files. Clone prepared literal patterns on first use. Keep constants worker-local.
Charge shared preparation counts once across shards, including requirement-cache insertion only on a miss.

**File dispatch.** Fill only host sources referenced by this job. Copy distinct_pairs and literal_positions once per
file. HostTables::fill validates actual cells and width,
retaining a refusal for dependent bindings only. Select supplied tables by alias. Memoize demand for Common and
discard Individual demand with the file. Record initial refusals before testing for work. If no runnable binding or
project contribution remains, return without a lend. For a notes-only file, still deliver requested notes and manifest.
Union reads_in_visit() over active layouts with contribution intent before requesting notes.
Checks uses witness only on precollected rows; Known includes typed empty. Discard Unavailable output.
Filter by bound.reads(binding) before emit or crossings. Union Render and screen needs by binding.
Keep one visit across loads. Populate each live BindingLayout once, with the actual path, observer and notes.
A successful in-visit layout read counts one regardless of relation count, a slice counts zero. On a layout fault
fail the entire file. Return accumulated ScanResult.counters on either status. Lint merges them before handling status.

**Driver state.** FileInputs implements PlanInputs and ScreenFile. FileResources owns the only mutable run dictionary.
Pass both views to run. The driver lends resources.symbols() to fill. They share the numbered supplier by scoped
interior borrow, held only during synchronous fill or render. Open write_filled(&prepared), lend the filler and
file dictionary to the provider, then keep buffers.filled(filler)? in the slot. For an answered whole bind,
walk catalog.columns(relation) in order. Check Node, Span and File extents against raw(slot) at their position.
On the first nonempty Symbol, bind_words initializes the slot map once. Preserve interning before later faults.
On success use bound(slot). A partial, empty or nonsymbol fill builds no map. Cache base Half translations by identity,
clear the own prefix per file and extend by exclusive u64 offsets with checked TextId reads. Keep each slot snapshot.
A malformed lazy fill overwrites affected job slots late; eager refusal retains its provider and relation.
Keep file and named dictionaries separate. Clear file indexes at the boundary and retain worker-bound records.

The SDK keeps checked metadata and its typed opener at the same ordinal; CLI registers pairs in provider order.
Pass Openers to new between Terms and Instruments. Open each active claimed ordinal once at worker open.
Keep the boxed WholeFileWorker in job scratch. Unclaimed files use the no-lend path.
Scan lends a WorkerFile to the selected worker once per file. Its visit_with enters the retained TypedReader.
Borrow the active state separately from the worker entry; restore the entry on every returned status.
Inside WorkerFile, erase only the source-level carry call. The concrete sink binds the source mapper and consumes the
borrowed crossing stream in order. Cell reads and render stay generic.
TypedReader visits a NumberedConsumer; consume<F: FactSource> retains F through the lend, pass and renderer.
Pull one request, render through F, intern by spelling, emit immediately, and stop before the tail on error.

**Native and rendered values.** Prefer an actual reader table for Nodes, Edges, Places and TokenLinks.
Use the injected Catalog for effective extent and tree reading.
Check token order before native access. Render and FitsRendered demand a native tree even with no native base. Size
tree writers by vocabulary width. Expose Fixed field
words only for fixed vocabularies, otherwise rebuild File words per visit. Union screens.tree_needs(binding) with
bound.reads(binding)?.tree by BindingNumber.
Supply ScreenFile::find, field_words and projection_domain from this binding's actual state. Only a successfully
prepared, demanded projection needs its domain. A step-scoped renderer borrows disjoint provider, file words and run
words; translate Rendered by spelling. NotApplicable adds no row. Unsupported returns its context and reason. Keep the
owned CapturePath stable while capture interns; check path membership and symbol range, preserving present empty text.

**Partial evaluation.** Read Programs::coverage(rule, slice) from admission. Preserve positive rows and the first
partial of a fill. For incomplete inputs, evaluate and publish inside FileBuffers::with_restricted_frame.
It restores the shared results in the same store. Unrestricted bindings reuse them. Propagate
repository/file uncertainty from input nodes before publication. Withhold uncertain negative/group results; exclude
affected right partitions before as-of ranking. A fault calls ended then request_ended, retaining bound records.
Host current-file, executable and read-failure facts come from ScanFile.read and independent ScanFile.executable. Filesystem.file
is partial for a missing file, complete for a present unreadable file; filesystem.read-failure stays complete.
Bypass contents exclusion on failed reads and cut bindings. ExactCandidate needs scratch proof; a failed candidate
runs. DeferredEmpty commits only after coverage.
Certify only eligible projected rows with no cut, layout
or partials, after late unknowns. Read surviving unique named schemas once in name order.
Refuse each requested schema with "provider returned the wrong number of named tables" on length mismatch.
Otherwise retain each result, error and partial separately.

**Publication.** Match buffers.table(node) after run. Materialized supplies an owned cheap handle, so publish or pack
can borrow the same buffers mutably. Prepare each emit layout on first ordinary or certified publication. Every admits
all rows. Only Listed skips null
File/Node subjects, tests other File/Node subjects against admitted files, and admits primitive subjects even for an
empty list. Convert the source absent identity to NULL before ordinary symbol interning. Type candidates in source
order, interning texts and paths before deduplication. EveryRow
retains duplicates; OnePerKey retains the lexicographically first typed payload. Write each retained row once with
writer.answer(values.into_boxed_slice(), place). Return the same run's AnswerWords with Rows for decoding.
Answer preserves conversion diagnostics. Fill preserves relation and width/length errors. Provider preserves the
producing language, actual named or catalog spelling and ProviderFault. Ordinary supplier errors remain Relation.

**Frontiers.** Register only projections without demands or tree filters. Reuse a registered output only for empty
local coverage; share base tables independently. Call the sink once with the source, buffers, file and an iterator of zero or more CarryTable items.
Cross_file binds one private source mapper and one WorkerTransfer for that call. It publishes each successful block
before polling again; a refusal preserves previous blocks and leaves the remaining iterator unpolled. Send one
frontier per binding and request, preserving Rows, Empty with partials, Refused and SyntaxRejected. Finalize the
transfer world once at shard end.

## 8. Performance

| Gain it carries (perf-gains.tsv row) | Where it lives | What in the contract it depends on |
|---|---|---|
| 6: three drivers joined (loss; admission half) | nothing here admits or re-shapes a request | `open` takes `Programs` already admitted; `scan` takes `EnabledRules` |
| 7: file-local rules leave the cross-file phase (dagster 26.13 -> 22.12 s; 1,245 -> 477 MiB) | carrying/: only what the plan's cut says crosses is sent; eligible unrestricted crossings share one packed block | `CrossFileSink::carry` once per source with lazy `CarryTable` items, `CrossFileSink::frontier` per cut rule |
| 8: pack lowered once per request (888 -> 586 M instructions), at risk | nothing lowers in `open` or `scan` | `scan` takes rule ordinals into one prepared set |
| 9: keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | a file's tree, words and bytes are borrowed for one `scan` | no keep flag, no cache in any signature |
| 12: fill on first use (whole) | scanning/file_inputs: up front only what build 139 fills up front, the rest on first read | operators' `PlanInputs::fill`, screen's `ScreenFile`, language's `FactSource::{fill, fills_are_complete}` |
| 13: frozen set | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. | fastapi: 412 requirement bindings at one and six shards, prep 0.351 CPU-s at ten; requirement programs equal at one and ten. Absolute six-versus-one median Ir difference divided by the one-shard median must fit the matched one-shard self-pair floor. Measure wall10, cpu10 and heap10 separately on all eight. Beat each fresh floor on fastapi, Django, pandas and dagster; hold hono, vite, clap and ripgrep at their individual floors. |
| 18: typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | answer_words: each typed row written once through `write_answers(&prepared, rows)`, each typed row written once (table decision 13, store decision 9) (M1) | `RuleAnswer::Rows { rows, words, partial }` |
| 20: one shared plan per reader (64.06 -> 52.95 CPU-s) | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. | `BoundPrograms::plan`, `JobRules` |
| 22: columns and indexes once per file version (-5.6 s) | file_relations/: Unrestricted bindings share a file frame. Each restricted binding runs inside FileBuffers::with_restricted_frame; a fault ends the frame and clears request memo. | `scan` once per file version |
| 24: one provider call per file (dagster 13.18 -> 12.33 s) | `scan` lends the file once; screen, fill and every rule read that lend | `ScanFile`, the language's numbered lend |
| 37: pools for columns and tables (-14 to -17%) | every store of the worker is made on its thread and ended there by `close`, all drawing on the thread's one column pool | `ScanEnv::Stores`, `ScanScratch::close` |
| 38: empty-run propagation (Django 16.28 -> 14.34 s) | inside `Run::run`: a stop leaf fills its relation through `PlanInputs::fill`, the relation's one whole fill of the file, and finds no row (operators decision 11; build 139's `fill_len` inside the fill) | `ScanEnv::Run` |
| 39: native reads as columns (16.29 -> 13.93 CPU-s) | every read static: store type fixed by the factory | `ScanEnv::Run: Run<Store>`, `ScanWorkers::Store` |
| 41: known-empty before the step (26.49 -> 18.14 s) | in `run`; `scan` adds no per-step crossing | `ScanEnv::Run` |
| 49: requirement cache per prepared program | in screen's prepared screens; `scan` only reads it | `ScanEnv::PrepareScreens` |
| 50, 51: file versions shared; absence known from the read | `ScanFile.read` is the corpus's value; no disk read here | `ScanFile.read` |
| 54: `PoolBudget::for_workers` | the store's constructor, not here | `ScanEnv::Stores` |

| Mechanism it must not change | Why |
|---|---|
| M1: answers are the store's packed answer rows | row 18 is these rows |
| M8 | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. |
| M12: one seeded dictionary per worker | ids shared by screen, fill and rules |
| M14 | Shared screens, per-worker tagged memo |
| M15: the screen runs twice (`contents`, `checks`) with the fill between | build 139's order |
| M16: the screen reads a store-table copy | build 139 copies once for the screen |
| M18 (superseded): build 139's per-file phase clocks are read only by the run-counters adapter at execute's points | the per-phase comparison with build 139; never a clock in this crate |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| Python start-up and CPU at one worker | fastapi lowering/admission 1,470,823,231 Ir | target 544,088,380 Ir; target zero SharedSteps::append from 282,041 and record the split remainder; expansion::lets 594,731 to 272,001; both gate cells beyond the noise floor (§2.4) |
| Frozen preparation | fastapi six-shard binding count 2,472 | fastapi: 412 requirement bindings at one and six shards, prep 0.351 CPU-s at ten; requirement programs equal at one and ten. Absolute six-versus-one median Ir difference divided by the one-shard median must fit the matched one-shard self-pair floor. Measure wall10, cpu10 and heap10 separately on all eight. Beat each fresh floor on fastapi, Django, pandas and dagster; hold hono, vite, clap and ripgrep at their individual floors. Python ten-worker walls: fastapi 0.276 s, Django 0.842 s, pandas 1.090 s, dagster 1.668 s. Preserve the 7.3% Tastemaker gain. |
| Named-relation gate (owner D2) | Dagster Ruff suppression through noqa-ranges, 2.651 to 0.680 s; Tastemaker rules that read the Rust named relation | Preserve the suppression gain and the Tastemaker check, with named partials kept separate. |
| G1 instructions in `ryo_execute` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less |
| G1 program total, same five | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| G2 peak memory, nine benches | same window | no worse than each bench's noise floor |
| dagster total CPU, one worker | 18.167 CPU-s, floor 0.75% | no worse than the floor |
| fastapi total CPU, one worker | 1.990 CPU-s, floor 1.67% | no worse than the floor |
| ten-worker wall | dagster 4,385.3 ms (1.15%); Django 1,898.9 ms (1.90%); pandas 2,141.9 ms (2.58%); fastapi 807.1 ms (3.95%) | no worse than the floor |
| start-up | dagster 299.1 ms (2.21%); Django 298.0 ms (2.69%); fastapi 298.5 ms (6.51%) | no worse than the floor |
| dagster peak, one worker | 419.3 MiB, floor 0.00% | no worse |
| row 18 | peak 1,510.0 MiB; retained answer bytes 58,324,039 | no more |
| per-step points (section 9), fastapi and dagster, InstrumentsOff | measured beside the new tree | +0.2% instructions or less |
| expected improvement: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster | gone |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ScanUseCaseImpl::<E: ScanEnv>::new` | `E::ScreeningPass: ScreeningPass<Store>`, `E::Run: Run<Store>`, `E::Stores: StoreFactory`, `E::Bind: Bind`, `E::PrepareScreens: PrepareScreensUseCase`, `E::Locate: Locate + Clone`, `E::Catalog: Catalog`, `E::Terms: Terms`, `E::Openers: WholeFileOpeners<E>`, `E::Instruments: Instruments` | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`); handed to inbound/lint |
| `ScreeningPassService::new` | `E::Screen`, `E::Instruments` | the same edges |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or a store type by name | `FileBuffers::open(&stores, share)` over the injected factory: in `open` (the host buffers) and at open for each active graph (its buffers) |
| a scheduler, thread, clock, cache, the disk | none: forbidden |
| Catalog and term conversion | ScanEnv::Catalog then ScanEnv::Terms passed through new |
| a global, static or singleton | none: forbidden |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| clocks always taken (`thread_cpu` from `cpu-time`, a dependency in every build) | the kit passed in; the run-counters adapter reads build 139's phases at execute's points |
| the `VEC_STEP_TIME` environment read and print (`check_session.rs:1653`) | dropped; the `execute.rule.evaluate` point |
| `ryo::node_counters` emitted unconditionally | lint's report adapter; execute returns `ScanCounters::{step_runs, nodes_made}` |
| `TM_CORPUS_INVENTORIES`, `TM_CORPUS_PROJECTS` environment reads | left behind with replay.rs (inbound/lint, edges/cli) |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `execute.open`, `execute.open.host_tables`, `execute.open.seeded`, `execute.open.tree` | `ScanUseCaseImpl`, once per worker | no |
| `execute.share` | `ScanUseCaseImpl`, once per call | no |
| `execute.scan` (per file) and `execute.scan.demand`, `.read_parse`, `.named`, `.project_tables`, `.clear`, `.next_file`; `execute.scan.bind` (during owner preparation) | `ScanUseCaseImpl` | yes |
| `execute.scan.contents`, `.fill`, `.checks`, `.publish` (per file) | `ScreeningPassService` | emit separate skipped and certified outcomes at commitment |
| `execute.rule.frame`, `.coverage`, `.evaluate`, `.carry`, `.reachable_partials`, `.covered_empty`, `.locate` (per rule per file) | `ScanUseCaseImpl` | outcomes `productive`, `empty`, `refused` at `.evaluate` |
| `execute.carry.gather` (per carried step) | `ScanUseCaseImpl` | yes |
| `execute.close` | `ScanUseCaseImpl`, once per worker | no |

execute.scan.evaluation encloses the posting at :1611 and discards staged time at :1420. Only it posts second.
Fill posts charged at :1278. Emit charged before leave; every entered point contributes its own METER row.
No engine code reads a clock. Build 139's clock keys (`Clock`'s `read_parse`, `screen`, `evaluate`, `bound_proofs`)
are filled only by the injected run-counters adapter at this crate's points: default and gate builds compose
`InstrumentsOff`, so they print 0 there; ryo-profile and the metered images carry real readings. No clock type is on the
listing.

Places with deliberately no point: locating one row (per row), decoding a filled node cell (per cell), the file's line
count (per element), and the five unit services (`ScanningService`, `CarryingService`, `CrossingOriginsService`,
`CompletenessService`, `FileRelationsService`), which take no kit and are measured at the points around them. The point
type `ExecutePoint` and its `From<ExecutePoint> for PointName` are private.

### 9.1 Component replays

Execute uses the nu-hex source roles in [its sheet](sheet.md). Each bench file exercises its own production
component directly. These are all seven covered implementation files in [the move inventory](moves.tsv).

| Production source | Replay file |
|---|---|
| `src/inbound/use_cases/scan/use_case.rs` | `benches/inbound/use_cases/scan.rs` |
| `src/domain/scanning/service.rs` | `benches/domain/scanning.rs` |
| `src/domain/screening_pass/service.rs` | `benches/domain/screening_pass.rs` |
| `src/domain/carrying/service.rs` | `benches/domain/carrying.rs` |
| `src/domain/crossing_origins/service.rs` | `benches/domain/crossing_origins.rs` |
| `src/domain/completeness/service.rs` | `benches/domain/completeness.rs` |
| `src/domain/file_relations/service.rs` | `benches/domain/file_relations.rs` |

The shared trait and execution order are defined in [ReplayCase and the shared runner](../../profiling.md#replaycase-and-the-shared-runner).

Tastemaker enforces three rules on this layout.

1. Each covered source file has its matching bench file.
2. Each matching bench file contains at least one implementation of the shared dev-tooling trait `ReplayCase`.
3. Every type implementing that trait in the file has a name ending in `Replay`. The crate chooses the prefix.

`benches/performance.rs` is the Cargo entry point for the shared runner. Compile the case modules in the
package's optimized library test harness under `#[cfg(test)]` at their owning modules. The runner selects
cases there so even a private service and its result can be exercised directly. Prepare the harness before
sampling. This keeps test access private and allows each case to run from a clean checkout with only the
execute package and its dependencies. Keep the existing N/4N growth checks.

Use a crate-owned capture from a pinned Django run. Record its project and engine revisions, settings,
file identity, worker state and fixture digest alongside the expected outputs. Restore inputs and recorded
collaborator replies in the original order. The shared runner supplies the kit, calls `prepare` before each
sample, measures `run`, and calls `verify` after measurement. Two independently selectable examples follow.

| Case | Prepare | Run | Verify |
|---|---|---|---|
| `ScanReplay` | Construct the production `ScanUseCaseImpl` with fixture-backed ports, the recorded scan input and worker scratch. | Call `ScanUseCase::scan` for that file. | Compare the scan counters, ordered findings, frontier writes and observed collaborator calls against the capture. |
| `ScreeningPassReplay` | Construct the production `ScreeningPassService` with the recorded screen responses and runner's kit. Restore the file's lent facts, symbols and scratch. | Call `ScreeningPass::pass` directly. | Compare the ordered binding identities and verdicts in `ScreenedFile::rules()` against the capture. |

For a local comparison, run the selected case on reference and candidate with the same capture and tool settings.
Both must reproduce the expected result. Keep fixture decoding and verification outside the measured interval.
The per-file case can report its CPU and the allocation or heap evidence from their separate profiler runs.
For a hot helper, measure the captured batch and retain the enclosing production point specified above.

### 9.2 Whole-program proof

Run the metered executable on the same pinned project and settings. The root supplies the kit to the real
scan and screening implementations and their dependencies. Verify the full findings against the reference.
For a captured file that exercises both screening passes, check its `execute.scan` span and the nested
`execute.scan.contents`, `execute.scan.fill` and `execute.scan.checks` spans. Compare local evidence using
the same point names and capture identity. Separate inclusive scan time from child time. Report process-wide
heap at process scope. Require the applicable tool evidence and documented host refusals specified in
[the profiling contract](../../profiling.md#92-where-the-numbers-come-out).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Does execute ask the language for the file, or take a file already opened? | execute asks: `ScanFile` carries identity and bytes; `scan` lends the file through the language's numbered lend | Accepted | "one file" stays in one crate |
| 2 | When are the merged plan and screens prepared? | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. Workers first-ask the remaining records under D1. | Accepted | owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat" |
| 3 | Who gives a file its share of the cross-file data? | project, through `ProjectTables` | Accepted | one crate builds that data once |
| 4 | The screen and the steps both fill a file's facts | two ports, one cache behind them, with a test that a relation is filled at most once per file | Accepted | one fill per relation per file |
| 5 | What form do findings take on the worker? | the store's packed answer rows (`RuleAnswer::Rows { rows, words, partial }`, made once per rule per file), as build 139 (M1); measured at the gate: row 18 on dagster, peak and retained answer bytes no worse than build 139 (58,324,039 bytes) | Made | row 18 rests on these rows |
| 6 | May same-layer crates import each other when acyclic? | yes: execute calls screen; project reads execute's output | Accepted | the graph stays acyclic |
| 7 | Main's per-step counting interface | dropped; per-file counts kept in `ScanCounters`; main's two observer tests are not restated | Accepted | nothing reads the per-step part |
| 8 | How many memory pools per worker? | one, lent back and forth between running a rule and filling facts; owned by operators' `FileBuffers`, whose stores on one worker all draw on its thread's one column pool (decision 22) | Accepted | two pools would split the memory budget |
| 9 | Generic ports against `use-case-ports`' `Arc<dyn ..Port>` | generic ports, one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it | Settled | a `dyn` per cell read costs about +0.7% on dagster (table spike); row 39 rests on static reads |
| 10 | Build 133's work-allowance warning | not brought back; a later feature | Accepted | no code exists on main or build 139 |
| 11 | Three build 133 contracts with no fate | the per-file scan is `scan`, the text ids are the run dictionary's, the plan codec is dropped | Accepted | each has one home |
| 12 | Build 133's scan and load scenarios | restate the 15 whose behaviour exists; 9 stay at build 133 (the two keyed-fill scenarios among them: fills are whole) | Accepted | only behaviour that exists is tested |
| 13 | How host text is numbered | `open` lends lint's `HostTables::fill` the worker's dictionary mutably, beside a store writer | Accepted | as build 139 |
| 14 | May a port execute calls be lent the worker's dictionary and a store writer? | yes: `HostTables::fill` and `ProjectTables::file_tables`, within one call, never kept (PATTERN.md section 7) | Accepted | as build 139 writes into the worker's run |
| 15 | How is a frontier addressed? | File, BindingPlace and RequestPlace identify the cut. CarrySource identifies the source language, reserved reasons and absent identity during pack. | Made | structure; frontier.rs:182 |
| 16 | How a binding refusal reaches lint | `FileRefusal::Unbound(BindingRefusal)`, the `RuleRefusal`'s sentence rendered once per worker | Made | build 139 answers every file of the binding with its sentence; `RuleRefusal` is not `Clone` |
| 17 | How the screening pass reaches the language's lend | `ScreeningPass::pass<F>` borrows the concrete FactSource through FileLend inside the typed visit | Made | build 139 screens and fills inside the `visit` callback; the scratch outlives the lend |
| 18 | Who says a file's project notes and manifest are wanted | lint, per file: `ScanFile.project: ProjectNotes` | Made | build 139 decides per file from its project slots and the manifest names (check_session.rs:1075-1092) |
| 19 | How workers share the one injected `Locate` | `ScanEnv::Locate: Locate + Clone + Send + Sync`; `open` clones it into each scratch | Made | `Locate` takes `&mut self` and keeps one file's line starts |
| 20 | Who types answer rows and holds their words | execute: `typed`, `Layout` and the answer words (build 139's answer.rs:1-58, :268-340) move here; each `RuleAnswer::Rows` carries the worker's `AnswerWords`; the store packs cells, lint decodes through `AnswerWords::read` | Made | store decision 9: `typed` reads the run's paths and texts, which are this crate's |
| 21 | How a named relation's partial read is carried | `PartialRead.relation: PartialRelation { Catalog(Relation), Named(RelationName) }` | Made | build 139 adds a named relation's raw reason to the rule's unknowns (check_session.rs:1514-1523), a catalog relation's through `unknown_message` |
| 22 | How many file buffers a worker keeps | one worker buffer set and seeded dictionary per compatible prepared load and target, including unclaimed, opened from the injected factory beside its shared graph at worker open; `open`'s host buffers hold the request's host tables; every store of the worker draws on its thread's one column pool | Made | a reading of the code (ledger L22): build 139 makes a fresh `Exec::new(&plan)` per reader visit (check_session.rs:990) over thread-local pools (finish.rs:155-185); one set across languages would mix node records of two plans |
| 23 | What does a homogeneous job select? | BindingPlace indexes the canonical load, ordinal, slice, actual host sources and layout. JobRules selects those places. | Made | structure; replay/batch.rs:302 |
| 24 | Which selections survive the file? | Cache Common demands by SelectionNumber. Discard each Individual demand at file end. | Made | reading of check_session.rs:1048-1053 |
| 25 | Which relations are filled before the checks screen | every demanded one when `FactSource::fills_are_complete` answers `Incomplete`; otherwise the screen's `asked_first`, those the language's `WalkEngine::coverage` answers `Absent` and the node tables; the rest on first read | Made | a reading of the code: build 139's check_session.rs:1209-1219; the partial reads it records gate certification (:1231-1243, :1301) |
| 26 | How a project read's failure reaches lint | `FileRefusal::Project(ProjectRefusal)`, the project's text, in `ScanError::ProjectTables` | Made | structure: build 139 answers every rule of the file with that text (project.rs:219, :233; check_session.rs:1416-1420) |
| 27 | Who numbers a crossing's output | this crate: a private `CrossingOutput`, numbered per worker and language by the moved `Registry::identify` where it binds the projections; no port names it | Made | structure (ledger L75, L62): build 139 numbers it beside the projection (contribution.rs:47-85, :88-135) |
| 28 | Who supplies term conversion? | The edge passes Catalog, Terms, Openers and Instruments to new in that order. | Made | structure; constructor injection |
| 29 | Where is shared preparation measured? | Enter execute.share around owner preparation and freeze. Charge requirement creation only once across opens. | Made | structure; upgrades.md §4.4 |
| 30 | When are answer words assigned? | Type and validate every admitted candidate before deduplication. EveryRow retains duplicates; OnePerKey keeps the lexicographically first typed payload. Attach one AnswerWords per run. | Made | reading of finish/session.rs:523-544 |
| 31 | Who declares the two relations covered by D2? | Their languages declare named relations. Read survivors through named, retaining partials separately. | Accepted | owner D2: "2. no fix it right now"; "we dont want an engine built around rules we're benchmarking on" |
| 32 | Which node records belong to the worker? | The worker completes context-dependent bindings at each node's first ask and keeps them across files. A bad pattern faults only in files reaching it. Section 4 shares the immutable recipes and compiled literals. | Made | reading of finish.rs:1220-1250, D1: "1. im not folowing" |
| 33 | Where do test doubles live? | Execute owns its mocks. All tests are private and exercise execute with local mocks. | Accepted | Owner D8: "crates should be self contained" |

## 11. Open items and not checked

The nonempty scan fixture needs an independently constructible PreparedProgram with the two selected roots.
Operators exposes only empty default construction. The ordinary populated graph value constructor is pending.

| Item | Owner | Why it is open |
|---|---|---|
| Per-rule split and cross-catalog merge | plan | Keep split; measure remaining SharedSteps::append calls. No cross-catalog merge implementation. |
| Frozen-set cells | execute | TypeScript and Rust ten-worker cells and cross-file correctness need measurement. Layered words and shared constant tables remain outside the measured upgrade. |
| Lines naming a ryo_table type depend on the table contract | domain/table | the table spike (gate-outcome.md section 8.9, S1) remains open pending repaired paired measurements |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
