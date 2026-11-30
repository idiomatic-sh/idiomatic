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
pub trait PrepareScreensUseCase: Send + Sync {
    /// Per worker: once per language it reads (`Claimed`), once for files no language claims (`Unclaimed`).
    fn prepare_screens(&self, programs: &Programs, bound: &BoundPrograms, target: ScreenTarget<'_>,
                       words: &mut impl Intern) -> Screens;
}

pub trait ScreenUseCase: Send + Sync {
    /// Before execute fills the file's facts.
    fn contents<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F,
                               scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
    /// After the fill; never turns a `Skip` back.
    fn checks<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F,
                             scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The file being screened; execute implements it.
pub trait ScreenFile {
    type Tree: TreeRead;
    type Reader<'r>: TableRead + Copy where Self: 'r;
    fn tree(&self) -> &Self::Tree;
    fn source(&self) -> ByteSlice<'_>;
    fn path(&self) -> SourcePath<'_>;
    fn words(&self) -> PositionWords<'_>;
    fn complete(&self) -> Completeness;
    fn read_in_part(&self) -> &[Relation];                          // never fills
    fn rows_known(&self, relation: Relation) -> RowsKnown;          // never fills
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>; // fills on first ask, lends in place
    fn any_word(&self, relation: Relation, column: ColumnNumber,
                test: impl FnMut(TextId) -> WordMatch) -> WordScan; // never fills
}

/// The three swappable parts the use cases are handed through `new`.
pub trait Price: Send + Sync { fn arrange(&self, program: &mut WitnessProgram); }
pub trait Clauses: Send + Sync {
    fn contents<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F,
                               scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
pub trait WitnessRun: Send + Sync {
    fn checks<F: ScreenFile>(&self, screens: &Screens, rules: &[RuleOrdinal], file: &F,
                             scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
pub struct WitnessProgram { /* opaque: the compiled witness program */ }
```

### 5.3 Factories (how an edge builds it)

```rust
impl<P: Price, I: Instruments> PrepareScreensUseCaseImpl<P, I> { pub fn new(price: P, kit: I) -> Self; }
impl<C: Clauses, W: WitnessRun, I: Instruments> ScreenUseCaseImpl<C, W, I> {
    pub fn new(contents: C, checks: W, kit: I) -> Self;
}
impl<I: Instruments> PriceService<I> { pub fn new(kit: I) -> Self; }
impl<I: Instruments> ClausesService<I> { pub fn new(kit: I) -> Self; }
impl<I: Instruments> WitnessRunService<I> { pub fn new(kit: I) -> Self; }
```

### 5.4 Key types

```rust
pub enum Verdict { Skip, Run, Absent, Answered }
pub enum ScreenTarget<'a> { Claimed(&'a ScreenLanguage<'a>), Unclaimed }
pub struct ScreenLanguage<'a> { pub kinds: &'a [NameText<'static>], pub fields: &'a [NameText<'static>],
                                pub words: SourceWords, pub relations: &'a [RelationOffer] }
pub struct RelationOffer { pub relation: Relation, pub offered: Offered }
pub struct Offered { pub numbered: Numbering, pub expands: Expansions, pub available: Availability, pub absent: Presence }
pub enum Numbering { Numbered, Unnumbered }
pub enum Availability { Available, Unavailable }
pub enum Presence { Absent, Present }

pub struct Screens;        // asked_first(&self) -> &[Relation]; requirement_programs(&self) -> Count
pub struct ScreenScratch;  // Default; absent(&self, RuleOrdinal) -> &[Presence];
                           // located(&self, &Screens, RuleOrdinal) -> impl Iterator<Item = LocatedNodes>;
                           // literal_positions(&self) -> Count
pub struct LocatedNodes<'a> { pub columns: &'a [LocationColumn], pub nodes: NodeSet<'a> }
pub struct NodeSet<'a>;    // iter(&self) -> impl Iterator<Item = Position>; occupancy(&self) -> Occupancy
pub enum LocationColumn { File, Node, Span }
pub enum Occupancy { Empty, Occupied }

pub struct Completeness { pub kinds: ProjectionCoverage, pub fields: ProjectionCoverage, pub words: ProjectionCoverage }
pub enum ProjectionCoverage { Complete, Partial }
pub enum Facts<R> { Rows(R), Unknown }
pub enum PositionWords<'a> { Projected(&'a [TextId]), NotProjected }
pub enum RowsKnown { Rows, NoRows, Unknown }
pub enum WordScan { Matched, NoneMatched, Unknown }
pub enum WordMatch { Matches, Misses }
```

Neither use case can fail: a pattern that does not compile is a need the screen cannot use, so the rule is `Run`; a
relation the screen cannot read is `Facts::Unknown`. `Screens` is `Send + Sync` and `ScreenScratch` is `Send`; a
compile-time assertion holds both. The exact listing (39 public items, 28 variant lines, 3 impl lines) is api.txt.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SCREEN-1 | The screen MUST NOT change a finding: a rule is `Skip` only when it provably finds nothing, and `Facts::Unknown` or a partial read MUST count as "maybe". | tests `the_screen_never_changes_a_finding`, `incomplete_alternatives_cannot_prove_absence`, `unknown_facts_never_skip`, `a_partial_read_never_skips_nor_answers` |
| REQ-SCREEN-2 | `Screens` MUST be built per worker at execute's `open`, once per language the worker reads, and then only read; neither pass builds anything. | test `prepare_builds_and_screen_builds_nothing` |
| REQ-SCREEN-3 | Each file MUST be screened by two calls: `contents` reads no fact and runs before execute's fill; `checks` runs after it and never undoes a `Skip`. Fact cells MUST be read in place, `facts` called at most once per relation per file, and the probes MUST NOT fill. | tests `the_contents_pass_reads_no_fact_and_its_skips_stand`, `a_screened_relation_is_read_in_place`, `screen_crossings_equal_the_cells_read`, `probes_never_fill` |
| REQ-SCREEN-4 | The screen MUST only read: it never runs a rule, writes a row, carries anything across files or decides applicability, and a reused scratch MUST keep nothing of the last file. | tests `screen_writes_no_row`, `a_partial_read_leaves_no_word_or_row_in_the_next_file`, `a_scratch_keeps_nothing_of_the_last_file` |
| REQ-SCREEN-5 | Nodes MUST leave only as a `NodeSet`, never as a bit mask, word slice or table type. | listing check (listing-diff.py); test `node_set_iterates_each_position_once` |
| REQ-SCREEN-6 | The crate MUST import exactly the nine crates of section 4. | `cargo tree` (brief S9); check-graph.py |
| REQ-SCREEN-7 | The built public API MUST equal api.txt line for line. | `cargo public-api` + listing-diff.py |
| REQ-SCREEN-8 | Every service MUST take the kit through `new`, generic, and enter only the points of section 9. | test `screen_enters_every_point`; profiling.py static |
| REQ-SCREEN-9 | Per-file allocations MUST be the same at N and 4N cells and files. | test `screen_allocations_independent_of_n` |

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
| M14: screens prepared per worker, once per language, at execute's `open` | build 139's `Retained` per worker; rows 19 and 49 rest on it |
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
| Lines naming a table type (`Position`, `NameText`, `CellWord`, `ColumnNumber`, `TreeRead`) depend on the table contract | domain/table | its spike measured variant B at +0.49% on dagster against +0.2% (domain/table/spike.md); no screen line depends on the lent reader it measured |
| `any_word` against build 139's `any_symbol`, and one witness program per language against one per admitted set | integrator | not measured; per-file work stays bounded by the active pairs |
| `RuleOrdinal` is one per binding only if one load has one set of host declarations | domain/programs | assumed by the programs sheet, not proved |
| A rule's step number is not its merged node; the map (build 139's `Bound.slots`) is taken at `open` | domain/plan, domain/programs | see domain/operators/sheet.md section 11 |
| The bodies of `pair_summary/exact.rs` and the witness evaluator were not read line by line | builder | the crate moves them unchanged; the tests of section 6 cover them |
| No `tm check` was run on a skeleton | integrator | runs at join (brief S9) |
