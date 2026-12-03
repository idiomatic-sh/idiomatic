# screen: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.13 | the spec work for this crate (this page, the sheet and listing cleaned) | open |
| ryo-fmx3.1.13.23.5.12 | the crate's build (brief.md) | open |

## 1. Purpose

screen decides, before a file's rules run, for each rule whether it can find anything in that file: no (`Skip`), maybe
(`Run`), only through inputs carried from other files (`Absent`), or exactly these nodes (`Answered`, no run needed). It
is its own crate because the decision is one concept with its own compiler and evaluator (build 139 spread it over 19
executor files, 6,882 lines without tests and 271 public items, driven by a 23-parameter call), and because execute must
be able to call it without owning its internals.

## 2. Scope

| In | Out |
|---|---|
| preparing the screens of a worker, once per language it reads and once for unclaimed files | running a program or writing rows (execute) |
| the contents pass, before execute fills the file's facts | filling a file's facts (execute, through `ScreenFile::facts`) |
| the checks pass, after the fill | deciding whether a rule applies to a file at all (execute, decision 5) |
| proving `Answered` and handing back the nodes | writing the `Answered` rows (execute) |
| interning the screen's own clause words into the worker's lent dictionary | carrying anything across files (project) |
| the language-aware part of each operator's screening meaning | the operator's own "can this produce rows" meaning (operators' `Gate` and step summary, decision 1) |

## 3. Definitions

| Term | Meaning |
|---|---|
| verdict | the screen's answer for one rule on one file: `Skip`, `Run`, `Absent` or `Answered` |
| screens (`Screens`) | the prepared, read-only witness program and clauses of one worker for one language |
| contents pass | the first per-file call; reads no fact, only the file's kinds, fields and words |
| checks pass | the second per-file call, after execute's fill; reads facts through the port |
| witness | a node or fact a rule needs to find anything; no witness means `Skip` |
| certificate | the proof behind `Answered`: the rule's rows are exactly these nodes |
| `ScreenFile` | the port through which the screen reads one file; execute implements it |
| partial read | a relation the language read only in part; never a reason to `Skip` |
| lent dictionary | the worker's dictionary, passed into one call and never kept |
| the kit | the injected measuring adapter `I: Instruments`; `InstrumentsOff` in product and gate images |
| build 139 | the reference build, commit 2a207464c, whose behaviour and speed the crate must equal |
| M14, M15, M16 | mechanisms of build 139 the crate keeps unchanged (mechanisms.md): per-worker preparation; two calls per file; facts read from execute's store-table copy |
| G1, G2, G3, G4 | gate cells of gate-nocopy.md: instructions, peak memory, allocator calls, no counting symbols in images |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, plan, programs, language, measure | regex =1.13.1, smallvec =1.16.3, rustc-hash =2.1.3, bumpalo =3.20.3 | execute (both use cases); edges/cli and edges/sdk build it | `prepare_screens`: worker x language; `contents`, `checks`: file; the port: relation x file |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Prepares a worker's screens, so each file can be screened without compiling anything per file.
pub trait PrepareScreensUseCase: Send + Sync {
    /// Builds the read-only screens of one worker for one target. Takes the loaded `programs`, the worker's `bound`
    /// programs, the `target` (a language, or the files no language claims) and the worker's dictionary `words`,
    /// lent for this call only, into which it interns the clause words. Returns the `Screens`. Never fails.
    /// Called by execute once per language the worker reads and once for unclaimed files, on the worker's first file of each.
    fn prepare_screens(&self, programs: &Programs, bound: &BoundPrograms, target: ScreenTarget<'_>, words: &mut impl Intern) -> Screens;
}

/// Screens one file in two passes, so rules that can find nothing are never run.
pub trait ScreenUseCase: Send + Sync {
    /// The first pass, before execute fills the file's facts: reads the tree, words, completeness and partial reads
    /// only, and writes `Skip` or `Run` into `verdicts[i]` for `rules[i]`. Never fails.
    fn contents<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
    /// The second pass, after the fill: reads facts through the port, keeps every `Skip` of the first pass, and
    /// writes `Skip`, `Run`, `Absent` or `Answered`. Never fails: an unreadable relation is `Facts::Unknown`.
    fn checks<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The file being screened, so the screen reads one file without knowing how it was filled. Implemented by execute, over the language's lend that execute's screening pass is handed (`FileLend`).
pub trait ScreenFile {
    /// The tree type; static, so no tree call is virtual.
    type Tree: TreeRead;
    /// The reader of a filled relation, lent in place, so no column is copied.
    type Reader<'r>: TableRead + Copy where Self: 'r;
    /// The file's syntax tree.
    fn tree(&self) -> &Self::Tree;
    /// The file's bytes, for text tests.
    fn source(&self) -> ByteSlice<'_>;
    /// The file's path, for path globs and captured paths.
    fn path(&self) -> SourcePath<'_>;
    /// One word per tree position, when a rule asked for words.
    fn words(&self) -> PositionWords<'_>;
    /// Which projections the language says are complete.
    fn complete(&self) -> Completeness;
    /// The relations read only in part in this file, whatever the cause; never fills.
    fn read_in_part(&self) -> &[Relation];
    /// Whether a relation has rows, without filling it.
    fn rows_known(&self, relation: Relation) -> RowsKnown;
    /// The filled relation: fills it on the first ask, then lends it in place.
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>;
    /// Scans one word column with `test` until a word matches, in place and without filling.
    fn any_word(&self, relation: Relation, column: ColumnNumber, test: impl FnMut(TextId) -> WordMatch) -> WordScan;
}

/// The cost order of the witness tests, so the cheapest tests run first. Swappable through `new`.
pub trait Price: Send + Sync {
    /// Orders the tests of one compiled witness program; keeps every test. Called once per worker per language.
    fn arrange(&self, program: &mut WitnessProgram);
}

/// The contents pass, swappable through `new`, so a different pass can be tried without touching the use case.
pub trait Clauses: Send + Sync {
    /// Same meaning and arguments as `ScreenUseCase::contents`; called by it once per file.
    fn contents<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}

/// The checks pass, swappable through `new`, so a different pass can be tried without touching the use case.
pub trait WitnessRun: Send + Sync {
    /// Same meaning and arguments as `ScreenUseCase::checks`; called by it once per file.
    fn checks<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}

/// A compiled witness program; opaque, so its layout stays private.
pub struct WitnessProgram { /* private */ }
```

### 5.3 Factories (how an edge builds it)

```rust
impl<P: Price, I: Instruments> PrepareScreensUseCaseImpl<P, I> {
    /// Builds the preparation use case from its cost order `price` and the measuring kit (`InstrumentsOff` in
    /// default builds). Called once by the edge that composes the crate.
    pub fn new(price: P, kit: I) -> Self;
}
impl<C: Clauses, W: WitnessRun, I: Instruments> ScreenUseCaseImpl<C, W, I> {
    /// Builds the screen use case from its two passes and the kit. Called once by the edge.
    pub fn new(contents: C, checks: W, kit: I) -> Self;
}
impl<I: Instruments> PriceService<I> {
    /// Builds the crate's own cost order (build 139's fixed price per test family) with the kit.
    pub fn new(kit: I) -> Self;
}
impl<I: Instruments> ClausesService<I> {
    /// Builds the crate's own contents pass with the kit.
    pub fn new(kit: I) -> Self;
}
impl<I: Instruments> WitnessRunService<I> {
    /// Builds the crate's own checks pass with the kit.
    pub fn new(kit: I) -> Self;
}
```

### 5.4 Key types

```rust
/// The screen's answer for one rule on one file, so execute knows whether to run it.
pub enum Verdict {
    /// The rule provably finds nothing here; execute answers it empty.
    Skip,
    /// The rule may find something; execute runs it.
    Run,
    /// The rule can find rows only through inputs carried from other files; `ScreenScratch::absent` says which.
    Absent,
    /// The screen proved the rows; `ScreenScratch::located` hands back the nodes and execute writes them.
    Answered,
}

/// What a preparation is for, so one call covers languages and unclaimed files alike.
pub enum ScreenTarget<'a> {
    /// The screens of one language's files.
    Claimed(&'a ScreenLanguage<'a>),
    /// The screens of files no language claims: no kinds, fields or words, every file relation available.
    Unclaimed,
}

/// What a language tells the screen, filled by the caller from the language contract.
pub struct ScreenLanguage<'a> {
    /// The language's node kind names.
    pub kinds: &'a [NameText<'static>],
    /// The language's field names.
    pub fields: &'a [NameText<'static>],
    /// The language's source words.
    pub words: SourceWords,
    /// What the language offers for each relation.
    pub relations: &'a [RelationOffer],
}

/// One relation and what the language offers for it.
pub struct RelationOffer {
    /// The relation.
    pub relation: Relation,
    /// What is offered.
    pub offered: Offered,
}

/// How a language offers one relation, so the screen knows what it may test.
pub struct Offered {
    /// Whether the relation is a numbered projection.
    pub numbered: Numbering,
    /// How the relation expands (the catalog's word).
    pub expands: Expansions,
    /// Whether the language fills it at all.
    pub available: Availability,
    /// Whether the relation can be absent from a file.
    pub absent: Presence,
}

/// Whether a relation is a numbered projection.
pub enum Numbering {
    /// It is numbered.
    Numbered,
    /// It is not.
    Unnumbered,
}

/// Whether a language fills a relation.
pub enum Availability {
    /// It fills it.
    Available,
    /// It does not.
    Unavailable,
}

/// Whether something is there; used for relations and for carried inputs.
pub enum Presence {
    /// It is absent.
    Absent,
    /// It is present.
    Present,
}

/// One worker's prepared screens for one target; read-only after preparation, `Send + Sync`.
pub struct Screens { /* private */ }
impl Screens {
    /// The relations to fill in one provider call before the screen runs.
    pub fn asked_first(&self) -> &[Relation];
    /// How many requirement programs were prepared (build 139's printed counter).
    pub fn requirement_programs(&self) -> Count;
}

/// One worker's per-file state between the two passes; reused across files, keeps nothing of the last file.
pub struct ScreenScratch { /* private */ }
impl ScreenScratch {
    /// For an `Absent` rule: per carried input, whether this file has none.
    pub fn absent(&self, rule: RuleOrdinal) -> &[Presence];
    /// For an `Answered` rule: the proved nodes, one item per emit.
    pub fn located<'a>(&'a self, screens: &'a Screens, rule: RuleOrdinal) -> impl Iterator<Item = LocatedNodes<'a>>;
    /// How many literal positions the file had (build 139's printed counter).
    pub fn literal_positions(&self) -> Count;
}

/// The nodes one emit of an `Answered` rule proved, with the columns to write them under.
pub struct LocatedNodes<'a> {
    /// The location columns of the emit.
    pub columns: &'a [LocationColumn],
    /// The proved nodes.
    pub nodes: NodeSet<'a>,
}

/// A borrowed set of positions; opaque, so no bit mask crosses the boundary.
pub struct NodeSet<'a> { /* private */ }
impl<'a> NodeSet<'a> {
    /// Each position once, in order.
    pub fn iter(&self) -> impl Iterator<Item = Position> + '_;
    /// Whether the set holds any position.
    pub fn occupancy(&self) -> Occupancy;
}

/// A location column of a certified answer.
pub enum LocationColumn {
    /// The file.
    File,
    /// A node.
    Node,
    /// A span.
    Span,
}

/// Whether a node set is empty.
pub enum Occupancy {
    /// No position.
    Empty,
    /// At least one position.
    Occupied,
}

/// Which projections the language says are complete, so the screen never skips on an incomplete one.
pub struct Completeness {
    /// The kind projection.
    pub kinds: ProjectionCoverage,
    /// The field projection.
    pub fields: ProjectionCoverage,
    /// The word projection.
    pub words: ProjectionCoverage,
}

/// Whether a projection is complete.
pub enum ProjectionCoverage {
    /// Every item is projected.
    Complete,
    /// Some items may be missing.
    Partial,
}

/// The answer of `ScreenFile::facts`.
pub enum Facts<R> {
    /// The filled relation's reader (zero rows included).
    Rows(R),
    /// The relation cannot be read here; the screen never skips on it.
    Unknown,
}

/// The answer of `ScreenFile::words`.
pub enum PositionWords<'a> {
    /// One word per tree position.
    Projected(&'a [TextId]),
    /// No rule asked for words.
    NotProjected,
}

/// The answer of `ScreenFile::rows_known`.
pub enum RowsKnown {
    /// The relation has rows.
    Rows,
    /// The relation has none.
    NoRows,
    /// Not known without filling.
    Unknown,
}

/// The answer of `ScreenFile::any_word`.
pub enum WordScan {
    /// A word matched.
    Matched,
    /// No word matched.
    NoneMatched,
    /// Not known without filling.
    Unknown,
}

/// The answer of the test `any_word` is handed.
pub enum WordMatch {
    /// The word matches.
    Matches,
    /// It does not.
    Misses,
}
```

Neither use case can fail: a pattern that does not compile is a need the screen cannot use, so the rule is `Run`; a
relation the screen cannot read is `Facts::Unknown`. `Screens` is `Send + Sync` and `ScreenScratch` is `Send`; a
compile-time assertion holds both. The exact listing (39 public items, 28 variant lines, 3 impl lines) is api.txt.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SCREEN-1 | The screen MUST NOT change a finding: a rule is `Skip` only when it provably finds nothing, and `Facts::Unknown` or a partial read MUST count as "maybe". | tests `the_screen_never_changes_a_finding`, `incomplete_alternatives_cannot_prove_absence`, `unknown_facts_never_skip`, `a_partial_read_never_skips_nor_answers` |
| REQ-SCREEN-2 | `Screens` MUST be built per worker, once per language the worker reads (on its first file of it), and then only read; neither pass builds anything. | test `prepare_builds_and_screen_builds_nothing` |
| REQ-SCREEN-3 | Each file MUST be screened by two calls: `contents` reads no fact and runs before execute's fill; `checks` runs after it and never undoes a `Skip`. Fact cells MUST be read in place, `facts` called at most once per relation per file, the probes MUST NOT fill, and per-file allocations MUST be the same at N and 4N. | tests `the_contents_pass_reads_no_fact_and_its_skips_stand`, `a_screened_relation_is_read_in_place`, `screen_crossings_equal_the_cells_read`, `probes_never_fill`, `screen_allocations_independent_of_n` |
| REQ-SCREEN-4 | The screen MUST only read: it never runs a rule, writes a row, carries anything across files or decides applicability, and a reused scratch MUST keep nothing of the last file. | tests `screen_writes_no_row`, `a_partial_read_leaves_no_word_or_row_in_the_next_file`, `a_scratch_keeps_nothing_of_the_last_file` |
| REQ-SCREEN-5 | Nodes MUST leave only as a `NodeSet`, never as a bit mask, word slice or table type; the built public API MUST equal api.txt line for line. | listing check (listing-diff.py); test `node_set_iterates_each_position_once` |

## 7. Behaviour

```gherkin
Feature: prepare the screens of a worker

  Scenario: a worker opens and reads one language
    Given a worker with its bound programs and its dictionary
    When execute calls prepare_screens with ScreenTarget::Claimed for that language
    Then one Screens is returned for that worker and language
    And the screen's clause words are interned into the worker's dictionary
    And a clause word and the same word in a file get one TextId

  Scenario: files no language claims
    Given a worker
    When execute calls prepare_screens with ScreenTarget::Unclaimed
    Then a Screens for unclaimed files is returned

  Scenario: two workers prepare alike
    Given two workers preparing their own Screens from one Programs
    When both screen the same files
    Then their verdicts are equal

Feature: screen one file

  Scenario: the contents pass reads no fact
    Given a counting ScreenFile
    When execute calls contents
    Then no facts, rows_known or any_word call is made
    And every verdict is Skip or Run

  Scenario: the checks pass keeps every Skip
    Given a rule the contents pass made Skip
    When execute calls checks after its fill
    Then that rule is still Skip

  Scenario: an unreadable relation never skips
    Given a rule whose relation answers Facts::Unknown
    When checks runs
    Then the rule is not Skip

  Scenario: a partial read never skips nor answers
    Given a file whose read_in_part lists a relation a rule reads
    When both passes run
    Then that rule is not Skip
    And no rule of that file is Answered

  Scenario: the screen proves the rows itself
    Given a rule the screen can certify
    When checks runs
    Then the rule is Answered
    And ScreenScratch::located hands back its nodes as a NodeSet
    And the rows execute writes from them equal the evaluated rows

  Scenario: inputs only from other files
    Given a rule that can find rows only through inputs carried from other files
    When checks runs
    Then the rule is Absent
    And ScreenScratch::absent names which carried inputs are absent

  Scenario: the screen writes nothing
    Given a counting ScreenFile and store fixture
    When both passes run
    Then no table is opened, no row is written and no rule is run
```

## 8. Performance

| Gain it carries (perf-gains.tsv row) | Where it lives | What in the contract it depends on |
|---|---|---|
| 11: empty-answer verifier removed | screen use case | `Verdict` is final: no verify call; execute does not re-check a `Skip` |
| 19: pair screen across the session (22.34 -> 17.04 CPU-s; pairs 557,238 -> 199,111) | prepare_screens | `prepare_screens` per worker at `open`, the merged screen of the worker's admitted rules, read by every file of the worker |
| 21: literal glob compiled once, answer reused per interned word (57.226 -> 36.237 CPU-s) | prepare_screens, optimize/passes/regexes | clause words and literal patterns bound to `TextId`s once per worker; Symbol cells arrive as `TextId`s; the glob from operators' `PreparedProgram::call` |
| 28: pair decisions for two more languages (hono 19,716 -> 4,196 pairs) | prepare_screens types | `ScreenLanguage` is data from the language contract; catalog names through `ryo_relations` |
| 29: first-half tests ordered by cost (Django 9.93 -> 8.91) | price/ | the order is fixed inside `Screens` by `Price::arrange`; no per-file cost lookup |
| 35: step summaries decide pairs (Django 11.60 -> 9.10; preparation 0.045-0.05 CPU-s) | prepare_screens | `PreparedProgram::{gate, summary, call, inputs}` read from the plan's steps |
| 49: requirement cache per prepared program (5,110 -> 552) | Screens | content clauses computed in `prepare_screens`, once per program, language and worker; no `Mutex` |
| 12: fill on first use (through the port) | ScreenFile | `facts` fills on the first ask; `rows_known`, `read_in_part`, `any_word` never fill |
| 24: one provider call per file (through `asked_first`) | Screens | `Screens::asked_first` |

Not this crate's: row 38 (execute). Lost on build 139: rows 26 and 46. Row 13 (one frozen prepared set shared by every
worker) is not carried: it is a later perf iteration.

| Mechanism it must not change | Why |
|---|---|
| M14: screens prepared per worker, once per language, on the worker's first file of it (execute decision 2) | build 139's `Retained` per worker; rows 19 and 49 rest on it |
| M15: two calls per file, `contents` before execute's fill, `checks` after | build 139's contents screen, fill, checks screen order |
| M16: `facts` reads execute's store-table copy, lent, never copied here | build 139 copies once for the screen; no second copy |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_screen` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less |
| G1 program total, same five | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| G2 peak memory | same window | no worse than its noise floor |
| per-step points (section 9), fastapi and dagster, InstrumentsOff | measured beside the new tree | +0.2% instructions or less |
| pairs asked | row 19 199,111; row 35 Django 111,944; row 28 hono 4,196 | equal |
| findings | 12 of 12 workloads | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `PrepareScreensUseCaseImpl::new` | `P: Price`, `I: Instruments` | edges/cli, edges/sdk; handed to execute |
| `ScreenUseCaseImpl::new` | `C: Clauses`, `W: WitnessRun`, `I: Instruments` | edges/cli, edges/sdk; handed to execute |
| `PriceService::new`, `ClausesService::new`, `WitnessRunService::new` | `I: Instruments` | edges/cli, edges/sdk |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a `PriceService`, `ClausesService` or `WitnessRunService` | through the use cases' `new` |
| the kit for a crate-private service (the twelve unit services take none) | the holder that calls them enters the point |
| a store, a `FileFacts`, a dictionary (except the one lent to `prepare_screens`) | `ScreenFile`, per call |
| one `Screens` shared across workers; a clock, global, static, `RefCell`, `Rc` or `Mutex` | none: forbidden |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| cargo feature `pair-diagnostics` | left behind; the phase clock becomes the `screen.prepare.*` points |
| `VEC_PAIR_METER`, `VEC_PAIR_TRACE`, `VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP`, `VEC_EXACT_DIAG` | left behind; counts through the kit's points |
| a pass-mode argument selecting contents or checks | two methods, `contents` and `checks` |
| `Meter`, `Sample`, `phase(..)` clock, `const PROFILE` | dropped; points through the kit |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `screen.prepare_screens` | `PrepareScreensUseCaseImpl`, whole call | in: rules handed; out: rules with a screen |
| `screen.prepare.live` | live roots | in: target steps |
| `screen.prepare.proof` | exact certificates | out: certified roots |
| `screen.prepare.rows_and_skips` | rows and skips | out: roots pushed |
| `screen.prepare.roots` | precheck schedule | no |
| `screen.prepare.arrange` | `PriceService` (cost order, then path compile) | no |
| `screen.prepare.bind_clauses` | clause binding | in: rules bound |
| `screen.prepare.bind_atoms` | atom binding | no |
| `screen.screen.contents` (per file) | `ClausesService` | in: rules screened; out: rules left `Run` |
| `screen.contents.populate` (per file) | clause projection fill | no |
| `screen.screen.checks` (per file) | `WitnessRunService` | in: rules not skipped by contents; out: rules left `Run` |
| `screen.checks.row_guards` (per file) | row guards | in: guards tried |
| `screen.checks.witness` (per file) | witness evaluation | out: roots still alive |
| `screen.checks.exact` (per file) | exact roots and locations | out: rules `Answered` |

Places with deliberately no point (per element or per token; measured out of process by crate): the engine-relation skip
(`Description::class_of`), the step compiler (`Builder::step`), one witness test, node-set evaluation, regex and glob
tests, the distinct-word scan, the per-family test counters, and each rule's verdict (counted as rows in and out of the
two pass points). The point type `ScreenPoint` and its `From<ScreenPoint> for PointName` are private.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where each operator's "can this produce rows" meaning lives | in operators (`Gate`, the step summary, each node's `call` and `inputs`); the screen keeps only the language-aware part | Accepted | one definition per operator; a new operator is screened from its own folder |
| 2 | May the screen answer a rule itself ("exactly these nodes")? | yes: `Verdict::Answered`; the screen gives the nodes, execute writes the rows; the case table is written in the same landing | Made | certified pairs are never evaluated |
| 3 | Prepare once and share across workers, or per worker? | per worker at execute's `open`, as build 139 (M14); one shared `Screens` is a later perf iteration | Accepted | move build 139's mechanism unchanged |
| 4 | One call per file or two with execute's fill between? | two calls, `contents` then `checks`, as build 139 (M15); one call is a later perf iteration | Accepted | move build 139's mechanism unchanged |
| 5 | Where rule applicability lives | in execute, not here | Accepted | it is a property of the rule and the parse, reported to the user, not a proof about rows |
| 6 | May same-layer crates import each other when acyclic? | yes (execute calls screen), written into the plan's import rules | Accepted | the screen is called inside execute's file lend; the graph stays acyclic |
| 7 | How the screen's clause words reach the worker's dictionary | `prepare_screens` interns them into the worker's dictionary it is lent within the one call, as build 139 | Accepted | keeps build 139's ids; the lend is PATTERN.md section 7's "lent within one call, never kept" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Lines naming a table type (`Position`, `NameText`, `CellWord`, `ColumnNumber`, `TreeRead`) depend on the table contract | domain/table | its spike measured variant B at +0.49% on dagster against +0.2% (the table spike); no screen line depends on the lent reader it measured |
| `any_word` against build 139's `any_symbol`, and one witness program per language against one per admitted set | integrator | not measured; per-file work stays bounded by the active pairs |
| `RuleOrdinal` is one per binding only if one load has one set of host declarations | domain/programs | assumed by the programs sheet, not proved |
| A rule's step number is not its merged node; the map (build 139's `Bound.slots`) is taken at `open` | domain/plan, domain/programs | see domain/operators/sheet.md section 11 |
| The bodies of `pair_summary/exact.rs` and the witness evaluator were not read line by line | builder | the crate moves them unchanged; the tests of section 6 cover them |
| No `tm check` was run on a skeleton | integrator | runs at join (brief S9) |
