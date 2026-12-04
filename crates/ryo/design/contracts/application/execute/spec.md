# execute: Technical Requirements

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
| per worker: keeping the job's rules, seeding its dictionary, writing the request's host tables (`open`); per worker and language, on its first file of it: binding the job's rules, merging the reader plan, preparing the screens, opening that language's file buffers | preparing or compiling programs (domain/programs) |
| per file: its demand once per rule selection, screening, filling facts (whole, up front or on first read, at most once), running the surviving rules, publishing answers (`scan`) | deciding which rules can answer (application/screen, which it calls) |
| packing what crosses to the cross-file phase and handing it, with each cut rule's part, to `CrossFileSink` | running the cross-file phase (application/project) |
| per-file counts (`ScanCounters`) | what an operator means (domain/operators, which it calls) |
| | spreading files over workers (inbound/lint, outbound/scheduler) |
| | reading bytes from disk (outbound/corpus); keeping anything between runs (outbound/cache) |

## 3. Definitions

| Term | Meaning |
|---|---|
| worker | one thread of the scan; owns one dictionary layer, the host buffers `open` makes and, per language it scans, one bound program set with its own file buffers; all its stores draw on the thread's one column pool |
| store (`Store`) | a worker's tables, made from the injected `StoreFactory` on the worker's thread (by `open` for the host tables, at a language's first file for its buffers), never handed out |
| scratch (`ScanScratch`) | the worker's state between files; made by `open`, ended by `close` on the same thread |
| enabled rules | the rules lint enables for one file, each with its syntax gate, row keeping and request place, under the number of their selection |
| job's rules (`JobRules`) | the rules the files lint gave one job select (build 139's `needed`); a language is bound over these only |
| rule selection (`SelectionNumber`) | one number per distinct set of enabled rules in the call; the file's demand is made once per selection |
| the fill | each relation a file's rules read is filled whole, at most once per file: before the checks screen when the language's fills are not complete, or when the screen asks it first, the language never answers it or it is a node table; otherwise on its first read by a step or the screen (build 139's check_session.rs:1209-1219, `packet.rs:210`, `:251`) |
| carried block | one packed table of rows a cut rule's step sends to the cross-file phase, numbered by `CarriedBlock` within one file's hand-over; equal crossings of several rules share one |
| hand-over key | a cut rule's part of one file is keyed by the file, the rule (`RuleOrdinal`) and its request (`RequestPlace`), and names its blocks in the order of its cut's crossings (build 139's `world.frontiers[slot]`) |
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
| table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, measure | rustc-hash =2.1.3 | inbound/lint (`share`, `open`, `scan`, `close`); application/project (`ScanScratch::symbols` in its `receive`); edges/cli and edges/sdk build it | `share`: call; `open`, `close`: worker; `scan`: file version |

`plan` is imported for the cut's `Crossing` and `NodeDemand` (`StepCount` is operators'); `tree` only for the reused
`FileTree` and `Locate`. Privately the crate implements `ryo_operators::PlanInputs`, `ryo_operators::Resources` and
`ryo_screen::ScreenFile` over one per-file fill-on-first-use cache, and calls `ryo_relations::Terms` (through
`TermsService`, named where called) and `ryo_tree::Locate`.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Scans one file version, so a request's rules run over each file once and its answers are handed up once.
pub trait ScanUseCase: ScanWorkers + Send + Sync {
    /// Screens the `file`, fills its facts (up front what build 139 fills up front, the rest on first read), runs the rules that survive and appends one outcome per enabled rule to `findings` (outcome i answers `file.rules.rules[i]`); each cut rule's part and its carried blocks go to `cross_file` during the same read. Binds the file's language over the job's rules in the worker's `scratch` if this is the worker's first file of it, and makes the file's demand once per rule selection. Returns the file's counts, or `ScanError` when the file was not delivered, the language's walk failed, or a project table was refused (`findings` is then unspecified). Called by lint once per file version.
    fn scan<X: CrossFileSink<Self::Store>>(&self, file: ScanFile<'_>, scratch: &mut ScanScratch<'_, Self::Store>, findings: &mut FileAnswers<Self::Store>, cross_file: &mut X) -> Result<ScanCounters, ScanError>;
}

/// The worker handle of the scan, so set-up happens once per call and once per worker, never per file.
pub trait ScanWorkers {
    /// The worker's store type, fixed by the injected factory; static, so the hot path makes no indirect call.
    type Store: Tables;
    /// What every worker of one call reads; `Sync`, so it is shared across workers.
    type Shared<'p>: Sync;
    /// Takes the request's `inputs` once per call, before the jobs spread; binds nothing.
    fn share<'p>(&self, inputs: ScanInputs<'p>) -> Self::Shared<'p>;
    /// Opens one worker on its thread for one job: keeps the job's `rules`, makes its host buffers from the factory, seeds its dictionary, clones the injected locate into it and writes the request's host tables; binds no language (each is bound over `rules` on the worker's first file of it). Returns the worker's scratch.
    fn open<'s, 'p>(&self, shared: &'s Self::Shared<'p>, share: WorkerShare, rules: JobRules<'s>) -> ScanScratch<'s, Self::Store>;
}

impl<'p, S: Tables> ScanScratch<'p, S> {
    /// Ends the worker on the thread that opened it and gives the pool's share back.
    pub fn close(self);
    /// The worker's dictionary, so project's `receive` reads the words of its blocks (answers carry their own `AnswerWords`); the store is never lent.
    pub fn symbols(&self) -> &Dictionary;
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
/// The swappable screening pass (contents screen, fill, checks screen, publish of `Answered`), so the screening can be tried in another form without touching the use case. Swappable inside this crate: `ScreenedFile` has no public constructor and `ScanScratch` no public field, so only this crate's services (and its test fixtures) implement it.
pub trait ScreeningPass<S: Tables>: Send + Sync {
    /// Screens one file with the language's `lend` of it, in the worker's scratch, and returns what survived. Called once per file by `scan`, inside the lend (build 139's screens and fill run inside the `visit` callback, check_session.rs:1095-1286).
    fn pass(&self, file: &ScanFile<'_>, lend: FileLend<'_, '_>, scratch: &mut ScanScratch<'_, S>) -> ScreenedFile;
}

/// What the language lends of one file for the length of its callback, so the screen and the fill read that lend.
pub enum FileLend<'l, 'a> {
    /// The language's numbered file (tree, facts, file words) and its per-file symbols, lent inside `NumberedReader::visit`.
    Lent { file: &'l mut NumberedFile<'a>, symbols: &'l mut Symbols },
    /// No language lends the file (unclaimed, or its read failed): the screen reads the scratch's empty tree, as build 139's `consume(None)`.
    NotLent,
}

/// A file's share of the cross-file data, so project builds that data once. Implemented by project.
pub trait ProjectTables: Sync {
    /// Writes the `wanted` project relations of `file` into the lent `fills` (writers of the worker's store), numbering Symbol cells in the lent `words`; `notes` are the bytes also sent to `CrossFileSink::notes`. Returns the partial reads, or a `FileRefusal`. Called once per file, only when a rule reads a project relation.
    fn file_tables(&self, file: FileId, notes: &Bytes, language: FileLanguage, wanted: &[Relation], words: &mut Dictionary, fills: &mut [&mut dyn TableFill]) -> Result<Vec<PartialRead>, FileRefusal>;
}

/// Where a file's cross-file contributions go, so the cross-file phase gets them during the same read. Implemented by project; it is also the `CarryNumbers` `Tables::pack` is handed, so a block's File and Symbol cells are numbered into the hand-over as build 139's `World::carry` numbers them.
pub trait CrossFileSink<S: Tables>: CarryNumbers {
    /// One packed block of `file`'s carried rows, numbered `block` within this file's hand-over; equal crossings of several cut rules share one block (build 139's `Rc<Block>`).
    fn rows(&mut self, file: FileId, block: CarriedBlock, rows: S::Packed);
    /// One cut rule's part of `file`, keyed by `rule` and `request`; called once per enabled cut rule, after the blocks it names (build 139's `world.frontiers[slot]` and the slot's answer).
    fn frontier(&mut self, file: FileId, rule: RuleOrdinal, request: RequestPlace, part: CutFrontier<'_>);
    /// The project notes `language` wrote for `file`; called when `ScanFile.project` is `Wanted` and a language claims the file, even when no rule runs on it.
    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes);
    /// `file`'s text, when `ScanFile.project` names it a manifest and it was read.
    fn manifest(&mut self, file: FileId, text: ManifestText);
}

/// A carried block's number within one file's hand-over.
pub struct CarriedBlock(pub u32);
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
    fn fill(&self, relation: HostedNumber, words: &mut Dictionary, fill: &mut dyn TableFill);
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
pub struct PartialCause(pub Box<str>);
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
```

### 5.3 Factories (how an edge builds it)

```rust
/// The scan's collaborators, named once by the edge (form B: more than three collaborators).
pub trait ScanEnv: Send + Sync {
    /// The store factory; `open` makes each worker's store from it.
    type Stores: StoreFactory + Send;
    /// The screening pass.
    type ScreeningPass: ScreeningPass<<Self::Stores as StoreFactory>::Store>;
    /// The operators' run over the worker's store.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Programs' binder, called once per worker per language, on the worker's first file of it, over the job's rules.
    type Bind: Bind;
    /// Screen's preparer, called once per worker per language, on the worker's first file of it.
    type PrepareScreens: PrepareScreensUseCase;
    /// Tree's locate, for the places of rows found while the tree is lent; `open` clones one into each scratch, since its calls take `&mut self`.
    type Locate: Locate + Clone + Send + Sync;
    /// The measuring kit (`InstrumentsOff` in default and gate builds).
    type Instruments: Instruments;
}
impl<E: ScanEnv> ScanUseCaseImpl<E> {
    /// Builds the scan from its seven collaborators. Called once by the edge that composes the crate.
    pub fn new(pass: E::ScreeningPass, run: E::Run, stores: E::Stores, bind: E::Bind, prepare: E::PrepareScreens, locate: E::Locate, kit: E::Instruments) -> Self;
}
impl<Sc: ScreenUseCase, I: Instruments> ScreeningPassService<Sc, I> {
    /// Builds the crate's own screening pass over screen's `ScreenUseCase` and the kit.
    pub fn new(screen: Sc, kit: I) -> Self;
}
```

### 5.4 Key types

```rust
/// What one call scans, handed once to `share`.
pub struct ScanInputs<'p> {
    /// The loaded programs of the request.
    pub programs: &'p Programs,
    /// The screens' requirement cache lint keeps beside that `Programs`, handed unchanged to `prepare_screens` (build 139's cache on `Program`, check_session.rs:63-65, :134-142).
    pub requirements: &'p ScreenRequirements,
    /// The rules of the call, every request's: the set each job's `JobRules` and each file's `EnabledRules` draw from; no worker binds over it.
    pub rules: &'p [RuleOrdinal],
    /// The languages of the run, in `LanguageNumber` order.
    pub languages: &'p [ScanLanguage<'p>],
    /// The run's paths; a hosted File cell is numbered by its path's place here.
    pub paths: &'p [SourcePath<'p>],
    /// Each request's host tables.
    pub hosted: &'p [&'p dyn HostTables],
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
    pub project_tables: &'f dyn ProjectTables,
    /// Whether the cross-file phase wants this file's notes and manifest (build 139's project slots of the file, not yet given).
    pub project: ProjectNotes,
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
    /// The selection these rules are: equal sets of enabled rules share one number in a call, so the file's demand is made once per selection (build 139's `jobs.common_id()`).
    pub selection: SelectionNumber,
    /// The rules, in the order the outcomes answer them.
    pub rules: &'f [EnabledRule],
}
/// One distinct rule selection of the call, numbered by lint.
pub struct SelectionNumber(pub u32);
/// The rules the files of one job select, handed to `open` (build 139's `needed`); a language is bound over these only.
pub struct JobRules<'j>(pub &'j [RuleOrdinal]);

/// One rule enabled for one file, with its own properties set at load (data, not switches).
pub struct EnabledRule {
    /// The rule.
    pub rule: RuleOrdinal,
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
pub struct RequestPlace(pub u32);

/// One file's findings: one outcome per enabled rule, the file's own findings only.
pub struct FileAnswers<S: Tables> {
    /// The outcomes: `scan` appends one per enabled rule, outcome i answering `ScanFile.rules.rules[i]` (a rule may be enabled twice under two requests); a cut rule's answer is project's, and lint reads it there.
    pub rules: Vec<RuleOutcome<S>>,
}
/// One rule's outcome on one file.
pub struct RuleOutcome<S: Tables> {
    /// The rule.
    pub rule: RuleOrdinal,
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

/// The worker's answer words (build 139's `Arc<RwLock<Words>>`, answer.rs:16-58): only the texts and paths a kept row names; shared, so cloning it is a reference-count bump.
pub struct AnswerWords { /* private */ }
impl AnswerWords {
    /// Reads the words under one lock, held for a decoding loop, never per cell.
    pub fn read(&self) -> AnswerWordsRead<'_>;
    /// The empty words of one run (build 139's `run.answer_words.get_or_insert_with(Default::default)`, answer.rs:51-54); every answer that run types shares them.
    pub fn new() -> AnswerWords;
}
/// A finished answer table of the caller's buffers and its prepared answer shape, the value the one publish runs over.
pub struct AnswerTable<'t, S: Tables> {
    /// The emit's rows.
    pub table: &'t S::Table,
    /// The answer rows' prepared shape (the emit's columns and the two place columns), made once by the caller.
    pub prepared: &'t S::Prepared,
}
impl<S: Tables> AnswerTable<'_, S> {
    /// The one publish of an answer table (build 139's `publish_table`, finish/session.rs:523-544): keeps the `emit`'s admitted rows, one per key or every row, types each kept row once into the packed answer rows through `buffers`, numbering into `answer_words` only the texts (read from `words`) and paths (from `paths`) a kept row names, and writes each kept row's place from `place`. Called by `scan` once per evaluated rule per file and by project's cross-file run once per cross-file answer (build 139's `evaluate_covered`, :264); never per row.
    pub fn publish<L: Lookup>(self, answer_words: &AnswerWords, buffers: &mut FileBuffers<S>, emit: AnswerEmit<'_>, words: &L, paths: &[SourcePath<'_>], place: impl FnMut(RowNumber) -> Result<AnswerPlace, FileRefusal>) -> Result<S::Answers, FileRefusal>;
}
/// What one publish keeps of an answer table.
pub struct AnswerEmit<'e> {
    /// The subject column (build 139's `identity[0]`).
    pub subject: ColumnNumber,
    /// The key columns a finding is told apart by.
    pub key: &'e [ColumnNumber],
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
    /// Only rows whose subject names one of these files (the cross-file run's admitted file subjects).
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
pub struct AnswerText(pub Arc<str>);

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
    /// Project relations read in this file's own visit, from its own notes.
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
pub struct RuleCount(pub u64);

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
    /// The cross-file budget was exceeded.
    OverBudget,
    /// A fill did not complete.
    IncompleteFill,
    /// An operator failed.
    Operator(OperatorFault),
    /// The provider of a relation broke its contract.
    Provider { relation: Relation, fault: ProviderFault },
    /// A relation could not be read.
    Relation { relation: RelationName, cause: PartialCause },
    /// The rule could not be bound for the file's language (programs' `BoundPrograms::reads` refusal).
    Unbound(BindingRefusal),
    /// A project read of the file failed, with the project's text (build 139's "<path> is not in the project inventory", the language's project error, "unrequested project relation <name>").
    Project(ProjectRefusal),
    /// The store refused a table: a fill's `filled`, a carried block's `pack` or a typed answer (build 139's `fill_into`, `World::carry` and `typed` errors).
    Table(TableError),
}
/// A binding refusal's sentence: programs' `RuleRefusal` rendered once per worker by its `Display`, byte for byte.
pub struct BindingRefusal(pub Box<str>);
/// A project read's failure text, as build 139 answers it to every rule of the file.
pub struct ProjectRefusal(pub Box<str>);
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
| REQ-EXECUTE-2 | Set-up MUST happen at most once per worker: `open` keeps the job's rules, seeds the dictionary and makes the request's host tables; a language (or the unclaimed set) MUST be bound over the job's rules only, its reader plan merged, its screens prepared and its file buffers opened once per worker, on the worker's first file of it, never again; a file's demand MUST be made once per rule selection; nothing compiles. | tests `a_language_is_bound_once_per_worker_on_its_first_file`, `a_language_binds_only_the_job_s_rules`, `a_file_demand_is_made_once_per_selection`, `each_language_runs_over_its_own_file_buffers` |
| REQ-EXECUTE-3 | Each relation the file's rules read MUST be filled whole, at most once per file: before the checks screen when the language's fills are not complete (`FactSource::fills_are_complete`), or when the screen asks it first, the language never answers it or it is a node table; every other one on its first read, never if unread; a partial read the up-front fill records MUST keep the checks screen from certifying a rule that reads it. | tests `a_relation_is_filled_up_front_or_on_first_read_once`, `one_fill_serves_the_screen_and_the_steps_whichever_reads_first` |
| REQ-EXECUTE-4 | Memory MUST stay on its worker: every store of the worker is made on its thread from the injected factory, `close` ends them there, and no call hands a store in or out; callers write only through writers execute lends. | test `close_returns_the_pool_on_the_worker`; check-di.py |
| REQ-EXECUTE-5 | Nothing MUST be optional: every input is always handed; a part a file does not need is simply not called. | listing check "nothing is optional" |
| REQ-EXECUTE-6 | The crate MUST touch nothing outside: no disk read, no cross-file state, no kept cache, no thread. | Tastemaker `io-at-boundary` |

## 7. Behaviour

```gherkin
Feature: workers

  Scenario: share binds nothing
    Given a request's ScanInputs
    When lint calls share once for the call
    Then no program is bound and no word is interned

  Scenario: open sets up the worker once
    Given the shared inputs and a worker share
    When lint calls open on the worker's thread
    Then the worker's store is made from the injected factory
    And each request's host tables are written into its store through HostTables::fill
    And no language is bound and no screen is prepared

  Scenario: a language is bound on the worker's first file of it
    Given a scratch opened with the job's rules and three files of one language and one unclaimed file
    When scan runs on each
    Then that language is bound over the job's rules only, its plan merged, its screens prepared and its file buffers opened once, at its first file
    And the unclaimed set is bound once, at the unclaimed file
    And a language no file of the worker reads is never bound

  Scenario: close ends the store on the worker
    Given an open scratch
    When lint calls close on the same thread
    Then the pool's share is given back

Feature: scan one file

  Scenario: one file in, one answer out
    Given an open scratch and a file with its enabled rules
    When lint calls scan
    Then the language is asked once for the file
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
    Given three files with one rule selection and one file with another
    When scan runs on each
    Then the demand is made twice, once per selection

  Scenario: what crosses is packed and sent
    Given two cut rules whose crossings are equal in a file
    When scan runs
    Then the rows are packed once by execute and handed to CrossFileSink::rows as one CarriedBlock
    And each rule sends CrossFileSink::frontier with CutFrontier::Rows naming that block for that input
    And a cut rule the screen excludes sends CutFrontier::Empty

  Scenario: a file that cannot be read
    Given a ScanFile whose read is a CorpusError
    When scan runs
    Then the file is scanned as host-only, never a disk read
    And each rule's answer carries a PartialRead for each relation it reads but the host's own, with the read's cause
    And the cause is the host's text for Missing and Unreadable (build 139's ReadFailed.reason, check_session.rs:768, :834)
    And for Unstable "`<path>` changed while it was read" and for TooLarge "`<path>` is <size> bytes, more than the four-byte offsets of the engine can name" (build 139's corpus errors, core/outbound/corpus/errors.rs:15, :21)

  Scenario: a named relation read in part
    Given a language that gives a named relation's rows in part, with a reason
    When scan runs
    Then each rule reading it carries a PartialRead with PartialRelation::Named and that reason as its cause

  Scenario: a store refusal
    Given a fill whose filled answers a TableError
    When scan runs
    Then every enabled rule of the file answers RuleAnswer::Refused(FileRefusal::Table), or IncompleteFill for a fill on first use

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

## 8. Performance

| Gain it carries (perf-gains.tsv row) | Where it lives | What in the contract it depends on |
|---|---|---|
| 6: three drivers joined (loss; admission half) | nothing here admits or re-shapes a request | `open` takes `Programs` already admitted; `scan` takes `EnabledRules` |
| 7: file-local rules leave the cross-file phase (dagster 26.13 -> 22.12 s; 1,245 -> 477 MiB) | carrying/: only what the plan's cut says crosses is sent; equal crossings of one file share one packed block | `CrossFileSink::rows` per `CarriedBlock`, `CrossFileSink::frontier` per cut rule |
| 8: pack lowered once per request (888 -> 586 M instructions), at risk | nothing lowers in `open` or `scan` | `scan` takes rule ordinals into one prepared set |
| 9: keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | a file's tree, words and bytes are borrowed for one `scan` | no keep flag, no cache in any signature |
| 12: fill on first use (whole) | scanning/file_inputs: up front only what build 139 fills up front, the rest on first read | operators' `PlanInputs::fill`, screen's `ScreenFile`, language's `FactSource::{fill, fills_are_complete}` |
| 13: one frozen prepared set (parked), at risk | not this crate's item; a language is bound once per worker, on its first file (M8) | `ScanWorkers::{share, open}`, the seam for a later frozen set |
| 18: typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | answer_words: each typed row written once through `write_answers(&prepared, rows)`, each typed row written once (table decision 13, store decision 9) (M1) | `RuleAnswer::Rows { rows: S::Answers }` |
| 20: one shared plan per reader (64.06 -> 52.95 CPU-s) | the worker's reader plan is merged once per language, on its first file, over the job's rules (M8), with the language's own `FileBuffers` | `BoundPrograms::plan`, `JobRules` |
| 22: columns and indexes once per file version (-5.6 s) | file_relations/: one frame per file serves every rule | `scan` once per file version |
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
| M8: a worker binds a language and merges its reader plan once, on its first file of it, over the job's rules | build 139 binds a reader's `needed` bindings once per visit; row 20 |
| M12: one seeded dictionary per worker | ids shared by screen, fill and rules |
| M14: screens prepared once per worker and language | build 139's per-worker screens |
| M15: the screen runs twice (`contents`, `checks`) with the fill between | build 139's order |
| M16: the screen reads a store-table copy | build 139 copies once for the screen |
| M18 (superseded): build 139's per-file phase clocks are read only by the run-counters adapter at execute's points | the per-phase comparison with build 139; never a clock in this crate |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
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
| `ScanUseCaseImpl::<E: ScanEnv>::new` | `E::ScreeningPass: ScreeningPass<Store>`, `E::Run: Run<Store>`, `E::Stores: StoreFactory`, `E::Bind: Bind`, `E::PrepareScreens: PrepareScreensUseCase`, `E::Locate: Locate + Clone`, `E::Instruments: Instruments` | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`); handed to inbound/lint |
| `ScreeningPassService::new` | `Sc: ScreenUseCase`, `I: Instruments` | the same edges |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store or a store type by name | `FileBuffers::open(&stores, share)` over the injected factory: in `open` (the host buffers) and at a language's first file (its buffers) |
| a scheduler, thread, clock, cache, the disk | none: forbidden |
| another crate's service; the kit for the five unit services | through `new`; the holder enters the points; relations' stateless `TermsService` is named where called, as relations' spec.md section 9 allows (ledger L60) |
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
| `execute.scan` (per file) and `execute.scan.demand`, `.read_parse`, `.named`, `.project_tables`, `.clear`, `.next_file`; `execute.scan.bind` (per worker and language, at its first file) | `ScanUseCaseImpl` | yes |
| `execute.scan.contents`, `.fill`, `.checks`, `.publish` (per file) | `ScreeningPassService` | rules skipped or answered counted out of `.checks` |
| `execute.rule.frame`, `.coverage`, `.evaluate`, `.carry`, `.reachable_partials`, `.covered_empty`, `.locate` (per rule per file) | `ScanUseCaseImpl` | outcomes `productive`, `empty`, `refused` at `.evaluate` |
| `execute.carry.gather` (per carried step) | `ScanUseCaseImpl` | yes |
| `execute.close` | `ScanUseCaseImpl`, once per worker | no |

No engine code reads a clock. Build 139's clock keys (`Clock`'s `read_parse`, `screen`, `evaluate`, `bound_proofs`)
are filled only by the injected run-counters adapter at this crate's points: default and gate builds compose
`InstrumentsOff`, so they print 0 there; ryo-profile and the metered images carry real readings. No clock type is on the
listing.

Places with deliberately no point: locating one row (per row), decoding a filled node cell (per cell), the file's line
count (per element), and the five unit services (`ScanningService`, `CarryingService`, `CrossingOriginsService`,
`CompletenessService`, `FileRelationsService`), which take no kit and are measured at the points around them. The point
type `ExecutePoint` and its `From<ExecutePoint> for PointName` are private.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Does execute ask the language for the file, or take a file already opened? | execute asks: `ScanFile` carries identity and bytes; `scan` lends the file through the language's numbered lend | Accepted | "one file" stays in one crate |
| 2 | When does a worker bind? | per worker and language, on the worker's first file of it (and the unclaimed set on its first unclaimed file), over the job's rules (decision 23): bind, merge the reader plan, prepare the screens, open the language's file buffers (M8, M14); each node's bound record is made at its first ask (operators, owner D1); programs owns the binding code; a frozen set every worker reads is a later perf iteration | Made | the code's way (owner D1, "1. im not folowing"; M8): build 139 binds a reader's `needed` bindings once per visit and only for a reader that has files (check_session.rs:898-906, :952-953; replay/batch.rs:599-606) |
| 3 | Who gives a file its share of the cross-file data? | project, through `ProjectTables` | Accepted | one crate builds that data once |
| 4 | The screen and the steps both fill a file's facts | two ports, one cache behind them, with a test that a relation is filled at most once per file | Accepted | one fill per relation per file |
| 5 | What form do findings take on the worker? | the store's packed answer rows (`RuleAnswer::Rows { rows: S::Answers }`, made once per rule per file), as build 139 (M1); measured at the gate: row 18 on dagster, peak and retained answer bytes no worse than build 139 (58,324,039 bytes) | Made | row 18 rests on these rows |
| 6 | May same-layer crates import each other when acyclic? | yes: execute calls screen; project reads execute's output | Accepted | the graph stays acyclic |
| 7 | Main's per-step counting interface | dropped; per-file counts kept in `ScanCounters`; main's two observer tests are not restated | Accepted | nothing reads the per-step part |
| 8 | How many memory pools per worker? | one, lent back and forth between running a rule and filling facts; owned by operators' `FileBuffers`, whose stores on one worker all draw on its thread's one column pool (decision 22) | Accepted | two pools would split the memory budget |
| 9 | Generic ports against `use-case-ports`' `Arc<dyn ..Port>` | generic ports, one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it | Settled | a `dyn` per cell read costs about +0.7% on dagster (table spike); row 39 rests on static reads |
| 10 | Build 133's work-allowance warning | not brought back; a later feature | Accepted | no code exists on main or build 139 |
| 11 | Three build 133 contracts with no fate | the per-file scan is `scan`, the text ids are the run dictionary's, the plan codec is dropped | Accepted | each has one home |
| 12 | Build 133's scan and load scenarios | restate the 15 whose behaviour exists; 9 stay at build 133 (the two keyed-fill scenarios among them: fills are whole) | Accepted | only behaviour that exists is tested |
| 13 | How host text is numbered | `open` lends lint's `HostTables::fill` the worker's dictionary mutably, beside a store writer | Accepted | as build 139 |
| 14 | May a port execute calls be lent the worker's dictionary and a store writer? | yes: `HostTables::fill` and `ProjectTables::file_tables`, within one call, never kept (PATTERN.md section 7) | Accepted | as build 139 writes into the worker's run |
| 15 | The hand-over key between execute and project | blocks numbered by `CarriedBlock` within one file's hand-over (`rows`); each cut rule's part keyed by file, `RuleOrdinal` and `RequestPlace`, naming one `CarriedInput` per crossing of its cut in order (`frontier`); no port names `CrossingOutput` (decision 27) | Made | build 139 keys frontiers per slot and shares blocks by `Rc` (frontier.rs:182, :186); `CrossingOutput` is one worker's and one language's number |
| 16 | How a binding refusal reaches lint | `FileRefusal::Unbound(BindingRefusal)`, the `RuleRefusal`'s sentence rendered once per worker | Made | build 139 answers every file of the binding with its sentence; `RuleRefusal` is not `Clone` |
| 17 | How the screening pass reaches the language's lend | `ScreeningPass::pass` takes `FileLend` as an argument, inside the lend | Made | build 139 screens and fills inside the `visit` callback; the scratch outlives the lend |
| 18 | Who says a file's project notes and manifest are wanted | lint, per file: `ScanFile.project: ProjectNotes` | Made | build 139 decides per file from its project slots and the manifest names (check_session.rs:1075-1092) |
| 19 | How workers share the one injected `Locate` | `ScanEnv::Locate: Locate + Clone + Send + Sync`; `open` clones it into each scratch | Made | `Locate` takes `&mut self` and keeps one file's line starts |
| 20 | Who types answer rows and holds their words | execute: `typed`, `Layout` and the answer words (build 139's answer.rs:1-58, :268-340) move here; each `RuleAnswer::Rows` carries the worker's `AnswerWords`; the store packs cells, lint decodes through `AnswerWords::read` | Made | store decision 9: `typed` reads the run's paths and texts, which are this crate's |
| 21 | How a named relation's partial read is carried | `PartialRead.relation: PartialRelation { Catalog(Relation), Named(RelationName) }` | Made | build 139 adds a named relation's raw reason to the rule's unknowns (check_session.rs:1514-1523), a catalog relation's through `unknown_message` |
| 22 | How many file buffers a worker keeps | one `FileBuffers` per language it scans (and one for the unclaimed set), opened from the injected factory beside that language's `BoundPrograms` on its first file; `open`'s host buffers hold the request's host tables; every store of the worker draws on its thread's one column pool | Made | a reading of the code (ledger L22): build 139 makes a fresh `Exec::new(&plan)` per reader visit (check_session.rs:990) over thread-local pools (finish.rs:155-185); one set across languages would mix node records of two plans |
| 23 | Which rules a worker binds | the job's rules: `open(&shared, share, JobRules)`, computed by lint from the files it gave the job; binding at a language's first file covers those only; `open` relies on a job's files being one language's, as lint dispatches them (build 139's per-reader dispatch, replay/batch.rs:599-606) | Made | a reading of the code (ledger L46): build 139's `needed`, check_session.rs:898-906, :952-953; `requirement_bindings` keeps its meaning (:958) |
| 24 | How often a file's demand is made | once per rule selection, kept in the scratch by `EnabledRules.selection` (`SelectionNumber`, numbered by lint) | Made | a reading of the code (ledger L46): build 139's `FileDemand` in `demands` keyed by `jobs.common_id()` (check_session.rs:917-931, :1048-1053) |
| 25 | Which relations are filled before the checks screen | every demanded one when `FactSource::fills_are_complete` answers `Incomplete`; otherwise the screen's `asked_first`, those the language's `WalkEngine::coverage` answers `Absent` and the node tables; the rest on first read | Made | a reading of the code: build 139's check_session.rs:1209-1219; the partial reads it records gate certification (:1231-1243, :1301) |
| 26 | How a project read's failure reaches lint | `FileRefusal::Project(ProjectRefusal)`, the project's text, in `ScanError::ProjectTables` | Made | structure: build 139 answers every rule of the file with that text (project.rs:219, :233; check_session.rs:1416-1420) |
| 27 | Who numbers a crossing's output | this crate: a private `CrossingOutput`, numbered per worker and language by the moved `Registry::identify` where it binds the projections; no port names it | Made | structure (ledger L75, L62): build 139 numbers it beside the projection (contribution.rs:47-85, :88-135) |
| 28 | How the crate reaches `Terms` | relations' stateless `TermsService`, named and built where called; not through `ScanEnv` | Made | structure (ledger L60): relations' spec.md section 9 allows it for its unit services |
| 29 | Points for `share`'s freeze and declared terms | none: `share` hands `ScanInputs` on and calls no dictionary or `Terms` (`Shared<'p> = ScanInputs<'p>`); the declared terms are interned at domain/programs' load, inside its `programs.load` points | Made | structure: a point that measures no call would be entered empty |
| 30 | How an answer table is typed and published, in the scan and in the cross-file run | one public `AnswerTable::publish` (a value generic over the store, as `RuleAnswer<S>`) over a finished table with `AnswerEmit { subject, key, rows, admitted, origin }` and a place per kept row, and `AnswerWords::new` per run; the scan's evaluated rules and project's cross-file answers both call it, once per answer; the certified rows of the checks screen keep their own crate-private publish (build 139's separate `publish_locations`); words enter only when a kept row names them | Made | a reading of the code (PM ruling on R-EX-8): build 139's `evaluate_covered` (session.rs:264, project's) and the scan (:434) both call `publish_table` (:523-544) with the run's lazily filled `Words` (answer.rs:51-54, :275-329) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| A rule ordinal is one per binding only if one load has one set of host declarations | domain/programs | assumed, not proved; how lint maps an ordinal back to (request, rule, slot) is not checked |
| Lines naming a ryo_table type depend on the table contract | domain/table | the table spike (gate-outcome.md section 8.9, S1) records a pass |
