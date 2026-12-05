# screen: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.13 | the spec work for this crate (this page, the sheet and listing cleaned) | open |
| ryo-fmx3.1.13.23.5.12 | the crate's build (brief.md) | open |

## 1. Purpose

screen decides, before a file's rules run, for each rule whether it can find anything in that file: no (`Skip`), maybe
(`Run`), only through inputs carried from other files (`Absent`), or a candidate set of exact nodes (`ExactCandidate`)
or a tentative empty result (`DeferredEmpty`). It
is its own crate because the decision is one concept with its own compiler and evaluator (build 139 spread it over 19
executor files, 6,882 lines without tests and 271 public items, driven by a 23-parameter call), and because execute must
be able to call it without owning its internals.

## 2. Scope

| In | Out |
|---|---|
| preparing screens on the call owner per load and target | running rules or writing rows (execute) |
| the contents pass, before execute fills the file's facts | filling a file's facts (execute, through `ScreenFile::facts`) |
| the checks pass, after the fill | deciding whether a rule applies to a file at all (execute, decision 5) |
| proving `ExactCandidate` and handing back the nodes | writing the `ExactCandidate` rows (execute) |
| interning clause words into the call dictionary | carrying rows across files (project) |
| the language-aware part of each operator's screening meaning | the operator's own "can this produce rows" meaning (operators' `Gate` and step summary, decision 1) |

## 3. Definitions

| Term | Meaning |
|---|---|
| verdict | the screen's answer for one rule on one file: `Skip`, `Run`, `Absent`, `DeferredEmpty` or `ExactCandidate` |
| screens | Shared immutable roots, clauses and compiled comparisons for one target |
| contents pass | the first per-file call; reads no fact, only the file's kinds, fields and words |
| checks pass | the second per-file call, after execute's fill; reads facts through the port |
| witness | a node or fact a rule needs to find anything; no witness means `Skip` |
| certificate | the proof behind `ExactCandidate`: the rule's rows are exactly these nodes |
| `ScreenFile` | the port through which the screen reads one file; execute implements it |
| partial read | a relation the language read only in part; never a reason to `Skip` |
| lent dictionary | call dictionary borrowed during preparation |
| comparison | Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once. |
| requirement cache | `ScreenRequirements`: each rule's file requirements per language for one loaded `Programs`, shared by every worker (decision 9) |
| pattern memo | Publish a per-key initialization slot under the memo lock. Release the lock before compiling; reuse immutable results. |
| pattern answers | Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported scopes. |
| the kit | the injected measuring adapter `I: Instruments`; `InstrumentsOff` in product and gate images |
| build 139 | the reference build, commit 2a207464c, whose behaviour and speed the crate must equal |
| M14, M15, M16 | Owner preparation, two passes with a fill between, and a lent reader over execute’s store copy |
| G1, G2, G3, G4 | gate cells of gate-nocopy.md: instructions, peak memory, allocator calls, no counting symbols in images |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, plan, programs, language, measure | regex =1.13.1, smallvec =1.16.3, rustc-hash =2.1.3, bumpalo =3.20.3 | execute (both use cases); edges/cli and edges/sdk build it | `prepare_screens`: call x language; `contents`, `checks`: file; the port: relation x file |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Prepares shared screens before workers visit files.
pub trait PrepareScreensUseCase: Send + Sync {
    /// Expand each distinct admitted rule through bound.bindings and prepare each non-refused binding.
    /// Intern clause words in the call dictionary before freeze; return empty roots for empty admissions.
    fn prepare_screens(&self, programs: &Programs, requirements: &ScreenRequirements, bound: &BoundPrograms, admitted: &[RuleOrdinal], target: ScreenTarget<'_>, words: &mut impl Intern) -> Screens;
}

/// Screens one file in two passes, so rules that can find nothing are never run.
pub trait ScreenUseCase: Send + Sync {
    /// Suppress contents exclusion on failed host reads and cuts.
    /// Early Skip requires a proved exclusion, no fact or named reads and known permission.
    /// Retain other candidates in scratch with Run until fill completes. Execute commits only when relevant unknowns are empty.
    fn contents<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
    /// The second pass, after the fill: reads facts through the port, keeps every `Skip` of the first pass, and
    /// writes `Skip`, `Run`, `Absent`, `DeferredEmpty` or `ExactCandidate`. Never fails: an unreadable relation is `Facts::Unknown`.
    fn checks<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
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
    /// Whether the language read the file whole or recovered its tree from syntax errors; on a recovered parse the
    /// checks pass runs no witness program (decision 15).
    fn parse(&self) -> ParseRecovery;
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
    /// Scans one word column with `test` until a word matches, in place and without filling; a cell whose word has no
    /// number in the worker's dictionary is handed as its text.
    fn any_word(&self, relation: Relation, column: ColumnNumber, test: impl FnMut(ScreenWord<'_>) -> WordMatch) -> WordScan;
    /// The text of a word of the worker's dictionary, for the regex, glob and captured-suffix tests; an id at or above
    /// the dictionary's count answers the empty text (symbols, L17).
    fn test_text(&self, word: TextId, test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch) -> WordMatch;
    /// The current file's field-code vocabulary resolves field presence for this tree.
    fn field_words(&self) -> &[CellWord];
    /// Ordinary dictionary identity for literal membership and indexed positions.
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup;
    /// Whether the installed projection at this binding and crossing reads its origin domain.
    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand;
}

/// The cost order of the witness tests, so the cheapest tests run first. Swappable through `new`.
pub trait Price: Send + Sync {
    /// Orders the tests of one compiled witness program; keeps every test. Called once per call per language.
    fn arrange(&self, program: &mut WitnessProgram);
}

/// The contents pass, swappable through `new`, so a different pass can be tried without touching the use case.
pub trait Clauses: Send + Sync {
    /// Same meaning and arguments as `ScreenUseCase::contents`; called by it once per file.
    fn contents<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}

/// The checks pass, swappable through `new`, so a different pass can be tried without touching the use case.
pub trait WitnessRun: Send + Sync {
    /// Same meaning and arguments as `ScreenUseCase::checks`; called by it once per file.
    fn checks<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}

/// A compiled witness program; opaque, so its layout stays private.
pub struct WitnessProgram { /* private */ }
```

External Price supplies family costs to WitnessProgram::arrange_by. The recursive schedule visits exact outputs first,
then positive roots, compacts reachable tests and groups them. External Clauses and WitnessRun can call
Screens::contents
or Screens::checks on matching binding and verdict slices. Both write proofs in the supplied scratch. A strategy can
leave a binding Run without making a proof.

Screen keeps its independent preparation mock, reader counters and Instruments log inside tests.
Screen’s private tests exercise both use cases and each of its three strategy implementations with local mocks.

### 5.3 Factories (how an edge builds it)

```rust
/// Selects the injected preparation services as a single environment.
pub trait PrepareScreensEnv: Send + Sync {
    /// Orders tests before path compilation.
    type Price: Price;
    /// Binds comparisons for shared screens.
    type Compare: Compare + Send + Sync + 'static;
    /// Classifies tree access.
    type Catalog: Catalog + Send + Sync;
    /// Identifies engine relations.
    type Description: Description + Send + Sync;
    /// Measures preparation.
    type Instruments: Instruments;
}
impl<E: PrepareScreensEnv> PrepareScreensUseCaseImpl<E> {
    /// Receives every collaborator at the edge.
    pub fn new(price: E::Price, compare: E::Compare, catalog: E::Catalog, description: E::Description, kit: E::Instruments) -> Self;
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
    /// A committed empty answer. Deferred exclusions remain Run until checks returns DeferredEmpty.
    Skip,
    /// The rule may find something; execute runs it.
    Run,
    /// The rule can find rows only through inputs carried from other files; `ScreenScratch::absent` says which.
    Absent,
    /// Screen offers exact nodes for projected words on an eligible whole, uncut binding. Execute checks layout before preparing rows and late coverage before publishing.
    ExactCandidate,
    /// Proposed empty result pending execute’s late coverage check.
    DeferredEmpty,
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
    /// The language's number, the key the requirement cache keeps its rules' requirements under.
    pub language: LanguageNumber,
    /// The language's node kind names.
    pub kinds: &'a [NameText<'static>],
    /// Preparation vocabulary; file projection uses ScreenFile::field_words indexed by the current tree code.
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

/// Whether something is there, used for relations and for carried inputs: the tree's one definition, re-exported (L69).
pub use ryo_tree::Presence;

/// ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion.
pub struct ScreenRequirements { /* private */ }
impl Default for ScreenRequirements {
    /// An empty cache, made with each loaded `Programs`.
    fn default() -> Self;
}

/// Immutable, Send + Sync screens shared by the workers for this target.
pub struct Screens { /* private */ }
impl Screens {
    /// Constructs the zero-binding result directly so any preparation implementation can return it.
    pub fn empty() -> Self;
    /// The relations to fill in one provider call before the screen runs.
    pub fn asked_first(&self) -> &[Relation];
    /// The screen's projection demand to union with the binding's base reads.
    pub fn tree_needs(&self, binding: BindingNumber) -> &[TreeNeed];
    /// Number of first requirement insertions in this preparation.
    pub fn requirement_programs(&self) -> Count;
}

/// One worker's state for one `Screens`: the two passes share file-local state.
/// Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported scopes.
pub struct ScreenScratch { /* private */ }
impl ScreenScratch {
    /// For an `Absent` rule: per carried input, whether this file has none.
    pub fn absent(&self, binding: BindingNumber) -> &[Presence];
    /// For an `ExactCandidate` rule: the proved nodes, one item per emit.
    pub fn located<'a>(&'a self, screens: &'a Screens, binding: BindingNumber) -> impl Iterator<Item = LocatedNodes<'a>>;
    /// New positions indexed on demand in this file. Reset at entry and count only extensions.
    pub fn literal_positions(&self) -> Count;
    /// Whole bindings reaching exact_inputs[0] after exclusion, before testing all exact roots.
    pub fn distinct_pairs(&self) -> Count;
}

/// The nodes one emit of an `ExactCandidate` rule proved, with the columns to write them under.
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

/// The answer of `ScreenFile::parse`.
pub enum ParseRecovery {
    /// Complete syntax or the empty no-reader tree; host facts remain available.
    Whole,
    /// Incomplete syntax recovered by the reader; suppress the witness pass.
    Recovered,
}

/// Runtime contribution of a successfully installed crossing projection to the absence mask.
pub enum DomainDemand {
    /// Include the dead origin when the projection needs its domain.
    Needed,
    /// Declined, absent or undemanded projection leaves the bit alone.
    Unneeded,
}
/// The result of lending a fact table.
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

/// One cell `any_word` hands its test, so a word the worker's dictionary lacks is still tested.
pub enum ScreenWord<'a> {
    /// Numbered word eligible for the tagged worker cache.
    Known(TextId),
    /// The cell's text, when its word has no number (build 139's CS/pairs.rs:251); tested directly, never kept.
    Text(TextBytes<'a>),
}
```

Neither use case can fail. A refused pattern leaves either polarity possible and prevents a dependent certificate. A
relation the screen cannot read is `Facts::Unknown`. `Screens` is `Send + Sync` and `ScreenScratch` is `Send`; a
compile-time assertion holds both. ScreenScratch implements Default. PriceService, ClausesService and WitnessRunService
implement Clone when their kit does. The exact listing (84 public items, 49 variant lines, 10 impl lines) is api.txt.

Execute initializes every binding to Run on a failed host read and bypasses contents for that file, even for
an unconditional negative clause. Checks starts with cleared file scratch in that case. The read-failure relation
remains available; the filesystem file row is partial only for a missing path. Execute reports the actual refusal.
For unknown permission execute includes the executable-permission relation in the pre-fill partials. Recovered syntax
permits early retirement only when its coverage leaves the binding’s reads whole. Execute holds certificate and
deferred empty candidates until late named coverage is available before publishing a result.

The owner prepares only successful bound.reads(binding) entries, using bound.cut(binding) and the matching
bound.crossings(binding) entries. It classifies all lexical candidates in one IdentifierTest::classify call with
equal-length input and output. Each distinct clause intersects prepared kinds with file.tree().kinds_present() and
ORs the field intersection once per file. Clause Fields/Words add to binding demand, including independent Render.
The worker checks partials before consulting or filling a relation. Project witnesses map unavailable to Unknown and
known empty to zero rows. The worker scopes each dictionary lookup or interning operation around the one dictionary.
Stable table handles allow an earlier reader to survive a different relation’s first fill.

Execute reads both last-file deltas once. Recovered files and deferred exclusions contribute zero distinct_pairs.
Count other Whole bindings before the all-roots check. Count only new indexed positions on demand, zero for no demand.
For each binding examined, the pass calls Instruments::outcome using the types.rs OutcomeName constants run, absent,
skip, exact_candidate and
deferred_empty. Only execute counts committed skipped and certified results.

### 5.5 Contract checks

`ScreenFile` (section 5.2) is implemented by execute, so its promises are checked in one test-only crate,
`crates/application/idiomatic-sh-ryo-screen-test` (library `ryo_screen_test`, `publish = false`), which depends on
`idiomatic-sh-ryo-screen` only. It exports one `pub fn` per promise and the macro
`ryo_screen_test::screen_file_cases!(<make>)`, where `<make>` is an expression that builds the implementation under test,
evaluated in each generated test. It exports no fake, mock or helper.

| Trait | Implemented by |
|---|---|
| `ScreenFile` | `FileInputs` in `idiomatic-sh-ryo-execute` |

| Promise | Trait line it checks | Check |
|---|---|---|
| `tree` is the file's tree | `ScreenFile::tree` | `tree_is_the_files_tree` |
| `source` is the file's bytes | `ScreenFile::source` | `source_is_the_files_bytes` |
| `path` is the file's path | `ScreenFile::path` | `path_is_the_files_path` |
| `parse` says whole or recovered | `ScreenFile::parse` | `parse_reports_recovery` |
| `words` is one word per tree position | `ScreenFile::words` | `words_one_per_position` |
| `complete` says which projections are complete | `ScreenFile::complete` | `complete_reports_the_language` |
| `read_in_part` never fills | `ScreenFile::read_in_part` | `read_in_part_never_fills` |
| `rows_known` never fills | `ScreenFile::rows_known` | `rows_known_never_fills` |
| `facts` fills on the first ask | `ScreenFile::facts` | `facts_fills_on_the_first_ask` |
| `facts` lends in place after the first ask | `ScreenFile::facts` | `facts_lends_in_place_after_the_first` |
| `any_word` never fills | `ScreenFile::any_word` | `any_word_never_fills` |
| `any_word` stops at the first match | `ScreenFile::any_word` | `any_word_stops_at_the_first_match` |
| `test_text` hands the dictionary word's text | `ScreenFile::test_text` | `test_text_reads_the_dictionary_word` |
| `test_text` beyond the count is the empty text | `ScreenFile::test_text` | `test_text_beyond_the_count_is_empty` |
| `field_words` is the current file's vocabulary | `ScreenFile::field_words` | `field_words_follow_the_current_file` |
| `find` is the dictionary's identity of a spelling | `ScreenFile::find` | `find_is_dictionary_identity` |
| `projection_domain` is per binding and place | `ScreenFile::projection_domain` | `projection_domain_per_binding_and_place` |

Execute runs `screen_file_cases!` from `src/domain/scanning/file_inputs/value_test.rs` through a dev-dependency
(execute spec 5.5). Screen implements `ScreenFile` nowhere, so it has no `tests/contract.rs`; its own tests of the
passes use a local counting `ScreenFile`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SCREEN-1 | The screen MUST NOT change a finding: a rule is `Skip` only when it provably finds nothing, and `Facts::Unknown` or a partial read MUST count as "maybe". | tests `the_screen_never_changes_a_finding`, `incomplete_alternatives_cannot_prove_absence`, `unknown_facts_never_skip`, `a_partial_read_never_skips_nor_answers` |
| REQ-SCREEN-2 | The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the dictionary. Workers MUST borrow it. | tests `shared_screens_answer_alike`, `prepare_builds_and_screen_builds_nothing`; upgrades §4.4 |
| REQ-SCREEN-3 | Test each distinct complete kinds/fields clause once per file, then each surviving word clause once per file stamp. Suppress contents exclusion on failed host reads and cuts. Early Skip requires a proved exclusion, no fact or named reads and known permission. Retain other candidates in scratch with Run until fill completes. Execute commits only when relevant unknowns are empty. Checks MUST preserve committed skips. Read fact cells in place, at most one facts request per relation/file, probes never fill. The allocation test supplies preallocated cells through a local ScreenFile and TableRead. | tests `the_contents_pass_reads_no_fact_and_its_skips_stand`, `a_screened_relation_is_read_in_place`; upgrades §1.4 |
| REQ-SCREEN-4 | Scratch MUST clear file indexes, masks, positions and flags. Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported scopes. Screen reads only. | tests `screen_writes_no_row`, `a_second_file_reuses_the_pattern_answers` |
| REQ-SCREEN-5 | Nodes MUST leave as NodeSet. Compare full rustdoc signatures including module paths, re-exports, generic bounds and lifetimes; compile the reader GAT and located borrow. | rustdoc review and `node_set_iterates_each_position_once` |
| REQ-SCREEN-6 | Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once. ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion. Binding failure MUST leave either polarity possible and invalidate the dependent exact proof. | tests `a_grouped_pattern_binds_once`, `requirements_computed_once_per_rule_and_language` |

Screening uses PreparedProgram::gate for witness propagation. Runtime frame admission belongs to operators.
Union combines branch-specific variables, common attributes and parent edges. Antijoin applies rejected_filter.
Use file.find for literal identity and indexed positions. A reserved ID retains its spelling through file.test_text.
The first filtered Fact request builds a value-to-node-position index per relation and column over the lent reader.
Reuse that index until file change. For absence, consult projection_domain for the binding and crossing; a declined
projection with the same static bound leaves its dead-origin bit clear.

The flat filter stores distinct clause masks once in Screens. For each surviving binding its kinds and field clauses
must all hold before testing word alternatives. A missing projection with incomplete coverage cannot eliminate a
possible alternative. Keep file answers in scratch; never mark a safely retired binding’s roots for Checks::exclude.
The load keeps per-rule step numbering (upgrades §2.6); map cut steps through the binding’s owned StepNodes.
The shared records are those in upgrades §4.3. Other operator records bind at first ask per worker and are retained
across files; a file faults only when it reaches its bad pattern.

## 7. Behaviour

```gherkin
Feature: prepare screens before spread

  Scenario: one owner prepares for all workers
    Given the admitted ordinals of one compatible load and language
    When the owner expands each ordinal into its non-refused bindings
    Then it prepares the roots and flat clauses once and freezes the dictionary
    And every worker borrows the same Screens and seeds its file dictionary
    And a clause word and the same word in a file get one TextId

  Scenario: files no language claims
    Given the owner preparing unclaimed files
    When execute calls prepare_screens with ScreenTarget::Unclaimed
    Then a Screens for unclaimed files is returned

  Scenario: grouped patterns
    Given two workers with the same prepared glob list
    When a candidate passes the literal gate
    Then one compiled comparison tests it
    And a matching tagged word entry avoids repeating the test

  Scenario: a recovered parse runs no witness screen
    Given a file whose ScreenFile::parse answers Recovered
    And a rule the contents pass excluded that reads nothing in part
    When checks runs
    Then no witness program runs
    And that rule is Skip

  Scenario: deferred exclusion
    Given a candidate whose provider returns a partial only during fill
    When checks reads the partials
    Then the candidate remains Run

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
    And no rule of that file is ExactCandidate

  Scenario: the screen proves the rows itself
    Given projected words and a certifiable binding with no cut, layout or partials
    When checks runs before named coverage arrives
    Then the rule is ExactCandidate
    And execute publishes only after checking layout and late coverage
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
| 11: empty-answer verifier removed | screen | A committed Skip needs no evaluation. |
| 19: session screen | preparation | Shared admitted binding roots; historical evaluated pairs 557,238 to 199,111 |
| 21: literal comparisons | prepare and scratch | Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once. Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported scopes. |
| 28: pair decisions for two more languages (hono 19,716 -> 4,196 pairs) | prepare_screens types | `ScreenLanguage` is data from the language contract; the injected `Catalog::tree_reading(relation)` identifies the SYNTAX pair by `TreeReading::Nodes` and the CHILD pair by `TreeReading::Edges` |
| 29: first-half tests ordered by cost (Django 9.93 -> 8.91) | price/ | the order is fixed inside `Screens` by `Price::arrange`; no per-file cost lookup |
| 35: step summaries decide pairs (Django 11.60 -> 9.10; preparation 0.045-0.05 CPU-s) | prepare_screens | `PreparedProgram::{gate, summary, call, inputs}` read from the plan's steps |
| 49: requirement reuse | owner | ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion. |
| 12: fill on first use (through the port) | ScreenFile | `facts` fills on the first ask; `rows_known`, `read_in_part`, `any_word` never fill |
| 24: one provider call per file (through `asked_first`) | Screens | `Screens::asked_first` |

Upgrades §§1 and 4 supply the flat filter and the shared prepared set in this build.

| Mechanism it must not change | Why |
|---|---|
| M14: The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the dictionary. | Per-program requirement synchronization and bounded worker memo |
| M15: two calls per file, `contents` before execute's fill, `checks` after | build 139's contents screen, fill, checks screen order |
| M16: `facts` reads execute's store-table copy, lent, never copied here | build 139 copies once for the screen; no second copy |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 screen instructions (fastapi, dagster, hono, ripgrep, root) | same build 139 workload | Per workload, judge screen at +0.2% only at or above 1% of reference instructions. Below that floor judge only the total; the total always has the +0.2% limit. |
| G1 program total, same five | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| G2 peak memory | same window | no worse than its noise floor |
| per-file points (section 9), fastapi and dagster, InstrumentsOff | measured beside the new tree | +0.2% instructions or less |
| Pair counters | matching reference workload, same suite and shards | Compare evaluated pairs on the row 19 one-worker Tastemaker session (trial da4a3a9dc), and pairs asked on Django (row 35), hono and vite (row 28), to the same counters on matching build 139 runs. |
| Fastapi, one worker | 2,222,024,569 Ir and 2,788,229 File::pass | 1,455,145,815 Ir and 350,349 calls; identical findings and replay receipts |
| Fastapi, six shards | 2,472 requirement_bindings and +3.98B Ir over one shard | 412 at every worker count and abs(Ir6 − Ir1) / Ir1 within the shard-specific one-shard self-pair noise floor; one and ten workers have equal requirement_programs; ten-worker prep 1.637 to 0.351 CPU-s |
| Python filter | Fastapi one-worker CPU and ten-worker wall, §1.4 | improve beyond the measured noise floor |
| Shared set | four Python ten-worker wall, CPU and heap cells, §4.4 | improve beyond each fresh floor; hold TypeScript and Rust at their individual floors; keep byte-equal replay and the 7.3% Tastemaker join gain |
| findings | 12 of 12 workloads | identical |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `PrepareScreensUseCaseImpl::new` | PrepareScreensEnv supplies Price, Compare, Catalog, Description and Instruments through new in that order. | edges/sdk and edges/cli |
| `ScreenRequirements::default` | nothing | inbound/lint, once per loaded `Programs`, kept beside it and handed through execute's `ScanInputs` |
| `ScreenUseCaseImpl::new` | `C: Clauses`, `W: WitnessRun`, `I: Instruments` | edges/cli, edges/sdk; handed to execute |
| `PriceService::new`, `ClausesService::new`, `WitnessRunService::new` | `I: Instruments` | edges/cli, edges/sdk |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a `PriceService`, `ClausesService` or `WitnessRunService` | through the use cases' `new` |
| the kit for a crate-private service (the twelve unit services take none) | the holder that calls them enters the point |
| a store, a `FileFacts`, a dictionary (except the one lent to `prepare_screens`) | `ScreenFile`, per call (`test_text` scopes the dictionary borrow) |
| a matcher of its own (`ryo_matching`, a compiled glob set) | operators' `Compare` through `PrepareScreensUseCaseImpl::new` |
| Catalog and Description | E::Catalog and E::Description through new |
| process globals | Publish a per-key initialization slot under the memo lock. Release the lock before compiling; reuse immutable results. ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion. |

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
| `screen.prepare.arrange` | `PriceService` (`Price::arrange`, the cost order; the paths pass after it is optimize's, inside `screen.prepare_screens`) | no |
| `screen.prepare.bind_clauses` | clause binding | in: rules bound |
| `screen.prepare.bind_atoms` | atom binding | no |
| `screen.screen.contents` (per file) | `ClausesService` | in: rules screened; out: rules left `Run` |
| `screen.contents.populate` (per file) | clause projection fill | no |
| `screen.screen.checks` (per file) | `WitnessRunService` | in: rules not skipped by contents; out: rules left `Run` |
| `screen.checks.row_guards` (per file) | row guards | in: guards tried |
| `screen.checks.witness` (per file) | witness evaluation | out: roots still alive |
| `screen.checks.exact` (per file) | exact roots and locations | out: rules `ExactCandidate` |

Places with deliberately no point (per element or per token; measured out of process by crate): the engine-relation skip
(`Description::class_of`), the step compiler (`Builder::step`), one witness test, node-set evaluation, regex and glob
tests, the distinct-word scan, the per-family test counters, and each rule's verdict (counted as rows in and out of the
two pass points). The point type `ScreenPoint` and its `From<ScreenPoint> for PointName` are private.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Operator screening ownership | Operators supplies the screen gate and typed operand roles. Screen combines union witnesses and antijoin rejected filters. | Accepted | structure |
| 2 | Certificate publication | Screen offers exact nodes for projected words on an eligible whole, uncut binding. Execute checks layout before preparing rows and late coverage before publishing. | Made | reading of the code |
| 3 | Preparation scope | The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the dictionary. | Accepted | mechanism, owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat" (upgrades §4) |
| 4 | One call per file or two with execute's fill between? | two calls, `contents` then `checks`, as build 139 (M15); one call is a later perf iteration | Accepted | move build 139's mechanism unchanged |
| 5 | Where rule applicability lives | in execute, not here | Accepted | it is a property of the rule and the parse, reported to the user, not a proof about rows |
| 6 | May same-layer crates import each other when acyclic? | yes (execute calls screen), written into the plan's import rules | Accepted | the screen is called inside execute's file lend; the graph stays acyclic |
| 7 | Clause identities | Intern into the call dictionary before freeze; workers seed from that dictionary. | Accepted | mechanism, D7 and upgrades §4 |
| 8 | Pattern binding | Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once. | Made | reading of the code, regexes.rs:28,83 |
| 9 | Requirement reuse | ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion. | Made | reading of the code, check_session.rs:65,134-142 |
| 10 | Compiled pattern reuse | Publish a per-key initialization slot under the memo lock. Release the lock before compiling; reuse immutable results. | Made | structure of the per-key cache for upgrades §4 shared preparation; D4 retains cross-call reuse |
| 11 | Worker text decisions | Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported scopes. | Made | reading of the code, pair_checks.rs:95-128 |
| 12 | Crossing domain | Map bound.node(binding, step); mark a dead origin only on projection_domain == Needed. | Made | reading of the code, pairs.rs:341-344 |
| 13 | What `screen.prepare.arrange` covers | `Price::arrange` only, entered by `PriceService`; the paths pass after it is optimize's and is measured inside `screen.prepare_screens` | Made | structure: a swapped `Price` cannot run optimize's pass |
| 14 | The moved names that clash with the contract's | build 139's struct `Clauses` (pair_skip.rs) becomes `ClauseList`; `cost::Price` becomes `TestPrice`; the crate-private compiler concept is `compile` (`Compile`, `CompileService`), so the public `WitnessProgram` is the only one of that name | Made | structure: names only |
| 15 | Witness coverage | Whole includes the empty no-reader lend. Recovered syntax suppresses witnesses; resolve deferred candidates after fill. | Made | reading of the code, check_session.rs:1108,1153,1280 |
| 16 | Test and probe collaborators | Mock foreign traits locally. Keep this crate's own test code private; the promises of `ScreenFile` are the test-only crate of section 5.5. Probe only screen’s public interface. | Accepted | Owner D8: "crates should be self contained" / "you can just mock the fixutr" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Real reader (TableRead + Copy) | domain/table | S1 is open. Cost claims for the real screen reader and every listing line naming a table type remain unproven until the repaired S1 comparison passes. |
| Sparse active set | integrator | Clear prepared root masks and need answers and scan all row guards before selected witness work. Bench many prepared roots with one active binding. |
| Per-rule step split (upgrades §2.6) | plan, programs | Retain per-rule cut-step numbering. The remaining SharedSteps::append instructions are measured at the gate; lowering across catalogs is unsettled. |
| Filter and shared screens | integrator | TypeScript and Rust effects unmeasured; hold to build 139. Cross-file frozen sharing beyond prototype vec driver unverified. |
| Whether plan's `Crossing.bound` prefers `KeyedBy` where build 139's `domain_steps` reads `Partition.domains` before `reach` | domain/plan | decision 12 reads either; a crossing bounded only `BelowAncestorDomain` gives no domain step, as build 139 ignores `ancestor_domains` there |
| The bodies of `pair_summary/exact.rs` and the witness evaluator were not read line by line | builder | the crate moves them unchanged; the tests of section 6 cover them |
| No `tm check` was run on a skeleton | integrator | runs at join (brief S9) |
