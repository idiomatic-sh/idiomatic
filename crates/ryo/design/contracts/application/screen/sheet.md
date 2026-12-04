# application/screen

The evidence sheet for application/screen: what exists on main and on build 139, what the drafted interface keeps and
why, with every quote checked against the code. spec.md states what the crate is; api.txt is the exact interface; this
page holds the reasons. Spec bead ryo-fmx3.1.13.23.4.171.13; drafting bead ryo-fmx3.1.13.23.4.10.

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c (build 139), B133 = f0219b3b3. Every quote is one line, two spaces,
`@rev:path:line`; check-quotes.py verifies each (section 11 gives the count).
"X" below is `crates/ryo/crates/executor/src` at TIP; "CS" is `X/check_session`.

## 1. Owns

Which of a file's programs can produce a row in that file, decided before they run.
Screen reports an early Skip, Run, absent carried inputs, a tentative empty result or candidate exact nodes.
Execute checks the actual layout before preparing exact rows and late partials before committing either candidate.

## 2. On main (f4ae3bd802)

**There is no unit of this name on main, and no screen in the tip's sense** (no per-file test of a rule's necessary
witnesses before evaluation). Three precursors exist, in three crates:

- **A per-operator presence contract, declared and read by nobody.** `execution_domain` states for each operator
  which inputs must have a row in a file for it to answer any row there:

  ```rust
  /// Says which inputs of an operator must have a row in a file for it to answer there; operators' `Gate` restores it.
  pub enum PresenceMask {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/presence/types.rs:12
      /// The operator contract's field holding that mask; written once and read nowhere on main.
      pub presence: PresenceMask,  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/types.rs:100
  /// Gives each operator kind its presence mask; the per-operator meaning decision 1 moves to operators.
  fn presence(kind: OperationKind) -> PresenceMask {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/service.rs:219
          /// A union answers when any of its two inputs has a row: the `AnyOf` case of the mask.
          Union => PresenceMask::AnyOf(InputMask(3)),  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/service.rs:227
  ```

  3 public items (`PresenceMask`, `InputMask`, `RowFailure`, in `presence/types.rs`, 50 lines). `git grep
  "\bpresence\b"` over `crates/ryo/crates/*.rs` finds the field written at `service.rs:213` and read nowhere: the
  destructuring at `service.rs:334-339` takes `contract`, `effects`, `absence` and drops the rest with `..`. Proof:
  doctests that name the types only; no behaviour test.
- **Emptiness at run time, per plan node** (the ancestor of perf row 38, which is execute's):

  ```rust
  /// One move of main's file pass over plan nodes; the ancestor of build 139's empty-run propagation (execute's).
  pub(crate) enum NodeMove {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:264
      /// The move that marks a plan node empty for this file, so its readers skip it.
      Empty(PlanNodeId),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:270
  ```

- **Rule applicability per file** (accepted syntax, and whether a rule governs the path):

  ```rust
      /// Main's per-file applicability gate (accepted syntax, path governance); applicability stays in execute.
      pub(in crate::application::file_analysis) fn gate_rules(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/gating/service.rs:90
      /// Asks which rules a file demands; main's form of "which rules apply here".
      fn demanded_rules(&self, governs: impl Fn(RuleIndex) -> Demand) -> Demands;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/prepared_execution/interface.rs:30
  ```

  Proof: one case row, `syntax_applicability_skips_only_gated_rules_and_names_the_reason`
  (`core/src/application/file_analysis/service_test/gating/test.rs:260`), one `#[test]`.
- Who calls them: `gate_rules` and `active_wanted` are called inside `core`'s `file_analysis` only; `NodeMove` inside
  `execution_runtime`'s file pass only; `PresenceMask` by no one.
- Tastemaker: no entry names any of the three.

**Build 133** (cited because the screen existed there and on neither side as a promise of the scan contract): the
`engine` crate's scan said "every program whose anchor occurs in the file runs" (doc of
`engine/src/inbound/use_cases/scan/interface.rs:1`), decided inside the scan by need verdicts and kind/field sets:

```rust
/// Build 133's per-file scan, whose promise "every program whose anchor occurs in the file runs" this crate now keeps.
pub trait ScanUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:24
/// Build 133's verdict on whether a program's need is met in a file; private to its scan.
pub(crate) enum NeedVerdict {  @f0219b3b3:crates/ryo/crates/engine/src/domain/needs/types.rs:9
/// Build 133's record of which node kinds a file holds; private to its scan.
pub(crate) struct NodePresence {  @f0219b3b3:crates/ryo/crates/engine/src/domain/scratch/types.rs:330
```

No public screen item there either: it was private to the scan.

## 3. On the perf branch (2a207464c)

**Where.** 19 files of the proof-of-concept crate, **6,882 lines without tests** (counted per file up to its
`#[cfg(test)]`): `X/pair_summary.rs` (1,892) and its nine sub-modules `X/pair_summary/{compact, cost, exact, groups,
paths, patterns, precheck, project, regexes}.rs` (2,276); `X/pair_checks.rs` (1,330 of 1,378) with `counts.rs` (49)
and `witness.rs` (83); `X/pair_skip.rs` (527 of 610); `CS/pairs.rs` (483) and `CS/pairs/atoms.rs` (121);
`X/first.rs` (50); `X/reader_run.rs` (42) and `X/reader_run/pairs.rs` (29). Every module is public from the crate
(`pub mod pair_summary;` `@2a207464c:crates/ryo/crates/executor/src/lib.rs:18`, likewise `first`, `pair_checks`,
`pair_skip`, `reader_run`, `check_session`).

**Public items: 271** by `^pub (struct|enum|fn|trait|type|const)` and `^ pub (const )?fn` over those 19 files
(pair_summary.rs 62, pair_checks.rs 55, pair_skip.rs 32, pair_summary/exact.rs 22, cost.rs 21, regexes.rs 12,
CS/pairs.rs 11, atoms.rs 10, patterns.rs 9, compact.rs 8, first.rs 7, precheck.rs 5, project.rs 5, witness.rs 4,
counts.rs 2, paths.rs 2, reader_run.rs 2, groups.rs 1, reader_run/pairs.rs 1). Public fields are not counted.

**Two screens, one after the other, per file.**

1. *The content screen* (`pair_skip`): from each program's plan, clauses of kinds, fields and identifier words that
   must occur in the file; tested against the kinds present in the tree, its fields and its distinct words, before
   any fact is filled. It retires a program outright only when the program reads no provider fact:

   ```rust
   /// A content clause: the set of kinds, fields or words of which one must occur for a rule to match.
   pub type Clause = Rc<BTreeSet<String>>;  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:7
   /// A rule's content clauses bound to the run's word numbers once, so files are tested by number.
   pub struct BoundSummary {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:308
       /// Binds clauses to word numbers through the run dictionary; becomes the clause binding in `prepare_screens`.
       pub fn bind(  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:316
   /// One file's kinds, fields and distinct words, tested against every rule's clauses.
   pub struct FileSummary {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:423
       /// Tells whether a rule's clauses rule it out for this file: build 139's contents pass.
       pub fn excludes(  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:446
   /// Derives a rule's content clauses from its plan; runs once per rule and language at preparation.
   pub fn file_requirements(  @2a207464c:crates/ryo/crates/executor/src/reader_run.rs:12
   ```

2. *The witness screen* (`pair_summary`, `pair_checks`, `CS/pairs`): an abstract run of every program's plan steps
   over witness domains (`Domain`, 28 variants) and needs (`Need`, 12 variants), compiled once into one program per
   set of programs, then evaluated per file over the tree and the facts it asks for; for some outputs it proves the
   exact nodes for execute to publish when layout and late coverage permit:

   ```rust
   /// The witness domains (28 variants) the compiler tracks per plan step; kept private in the screen.
   pub enum Domain {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:41
   /// The needs (12 variants) a step places on a file; kept private in the screen.
   pub enum Need {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:72
   /// The compiled witness program of a rule set; becomes the read-only `Screens`.
   pub struct Program {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:109
       /// The program's mutable per-file state behind a `RefCell`; moves into the per-worker `ScreenScratch`.
       pub scratch: std::cell::RefCell<super::pair_checks::Scratch>,  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:110
   /// The witness compiler walking a plan's steps; its methods split across four private concepts.
   pub struct Builder<'a> {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:240
       /// Compiles one plan step into domains and needs: the third switch over operators, split by decision 1.
       pub fn step<'a>(  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1335
   /// Compiles every rule's plan into one witness program; runs inside `prepare_screens`.
   pub fn prepare_plans(  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1701
   /// The proof that a rule's rows are exactly certain nodes; behind `Verdict::ExactCandidate`.
   pub struct Certificate {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/exact.rs:38
   /// The location columns a certified answer is written under; public again as `LocationColumn`.
   pub enum LocationColumn {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/exact.rs:46
       /// Picks the columns a witness test reads for this file; part of the checks pass.
       pub fn selected_columns(  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1183
   /// The driver-facing screen of a shard: build 139's prepared screens and their per-file calls.
   pub struct Checks {  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:13
       /// Builds the screen from the plan roots of a rule set; becomes `prepare_screens`.
       pub fn from_roots<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:35
       /// Screens one file after the fill: build 139's checks pass, now `WitnessRun::checks`.
       pub fn exclude(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:168
       /// The relations to fill in one provider call before the screen runs; now `Screens::asked_first`.
       pub fn asked_first(&self) -> Vec<l::Relation> {  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:353
       /// Hands out the certified nodes of a binding as a bit mask; becomes `ScreenScratch::located` with a `NodeSet`.
       pub fn exact_locations(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:371
   /// The reference shard's retained set; the call owner prepares shared screens under upgrades §4.
   pub struct Retained {  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:427
       /// Merges each admitted binding's roots for the target.
       pub fn merged<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:437
   ```

   The order of a screen's tests is a fixed price per test family, applied when the program is compiled:

   ```rust
       /// The fixed price of one witness test family, so cheap tests run first.
       pub fn price(self) -> u8 {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/cost.rs:39
   /// Orders a program's tests by price, leaving out omitted families; becomes `Price::arrange`.
   pub fn arrange(p: &mut Program, omit: u16) {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/cost.rs:207
   ```

**What the language tells it** (from the driver's language handle, turned into the screen's own two types):

```rust
/// The kinds and fields a language names, turned into the screen's own type; replaced by `ScreenLanguage`.
pub struct Vocab {  @2a207464c:crates/ryo/crates/executor/src/first.rs:7
/// What a language offers per relation (numbered, expands, available, absent); replaced by `Offered`.
pub struct Language {  @2a207464c:crates/ryo/crates/executor/src/first.rs:22
/// Builds that language description from the driver's parser; the caller now fills `ScreenLanguage`.
pub fn reader_declaration<L: FileSource>(parser: Option<&L>) -> first::Language {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:72
/// The language's source words, the screen's word list for the contents pass.
pub struct SourceWords {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:19
```

Build 139 compares two pairs of relation names as text:
`pub const SYNTAX: [&str; 2] = ["semantic-syntax", "syntax-tree"];`
`@2a207464c:crates/ryo/crates/executor/src/first.rs:4`
(and `CHILD` at `:5`). Screen compares the injected `Catalog::tree_reading(relation)` with `TreeReading::Nodes`
for SYNTAX and `TreeReading::Edges` for CHILD. Both constants hold typed catalog categories.

**Who calls it.** Only the driver `visit`, in `X/check_session.rs`, at lines 907 (`merged`), 962
(`file_requirements`), 966 (`BoundSummary::bind`), 1175 (`FileSummary::excludes`), 1211 (`asked_first`), 1286
(`Checks::exclude`), 1290 (`exact_roots`), 1302 and 1305 (`exact_locations` into `publish_locations`):

```rust
    /// The driver merges the shard's screens at set-up, once per shard: the call `prepare_screens` replaces.
    let (scope, screen, positions) = state.screens.merged(parser, programs, program_of, &needed, cut_of);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:907
                        /// The driver derives each rule's content clauses at set-up.
                        reader_run::file_requirements(&program.typed, &language)  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:962
                    /// The driver binds clause words through `run.sym`, so clause and file words share numbers (decision 7).
                    let requirements = Rc::new(BoundRequirements::bind(&clauses, &mut prerequisite_clauses, |word| run.sym(word)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:966
                    /// The contents pass runs per rule before the fill.
                    && contents.excludes(b.test, &b.requirements, |out| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175
                /// A rule with nothing to fill and no partial read is answered empty right after the contents pass.
                if excluded && b.facts.is_empty() && b.named.is_empty() && !unknown_permission {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1187
                /// The driver asks which relations to fill first, once per file.
                let asked = screen.asked_first();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1211
                        /// The driver reads the certified nodes of a binding after the checks pass.
                        if let Some(locations) = screen.exact_locations(positions[binding]) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1302
                                /// The driver writes a certified answer's rows; execute keeps this as the publish of `ExactCandidate`.
                                |(emit, ((rule, _, subject, keys), (columns, mask)))| finish::session::publish_locations(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1305
```

Outside the screening files, three more files name it: `X/finish/session.rs` and `X/finish/answer.rs` (the location
columns, to write a certified answer) and `X/lib.rs`:

```rust
/// Writes a certified answer's rows from its location columns; execute's, behind `Verdict::ExactCandidate`.
pub fn publish_locations(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:546
```

No file of the SDK, the benchmark crate or the lint images names a screening module (`git grep` at TIP).

**What it reaches back into** (why it cannot be lifted out as it is): the driver's `Program` (`plan.emits`,
`typed.steps`), `Partition` (`inputs`, `domains`, `reach`), the per-binding `Bound` (`facts`, `absent`,
`projections`, written by the screen at `CS/pairs.rs:336-346`), `project::Layout` (`relations`,
`witness_columns`), `Run` (`texts`, `ids`, `absent_word`, `kind_sym`, `field_sym`, `empty`,
`supplied_permission`), `host_columns::fill`, `finish::NULL`, and the packet's `has_rows`, `any_symbol`, `columns`.
`Checks::exclude` takes 23 parameters besides `self` (the plan's "25" is two too many). A cross-file program's
partial absence is written straight into the driver's binding:

```rust
                /// The screen writes a cross-file rule's absent inputs straight into the driver's binding; now `ScreenScratch::absent`.
                let (home, absent) = b.absent.get_or_insert_with(|| (id.0, Vec::new()));  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:336
```

and read by the cross-file phase (`CS/frontier.rs:93`).

**Build 139 frequency.** Prepared once per worker shard and per set of admitted programs (`Retained::merged`, kept in
`ReaderState`; `dispatch` gives every shard a fresh `ReaderState`, so ten workers prepare it ten times); a program's
file requirements once per program and reader, kept on the program behind a `Mutex`:

```rust
    /// The per-program requirement cache behind a `Mutex`, shared by every worker (decision 9).
    pub requirements: std::sync::Mutex<Vec<(Option<usize>, std::sync::Arc<Requirements>)>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:65
```

Per file: one content screen per (program, file) pair, memoised per bound clause; one witness screen run per file
over all its pairs.

**Proof on the tip.** 7 `#[test]`, all unit tests inside the files:

```rust
    /// Test: a missing shape leaves the word projection unasked; carried.
    fn a_missing_shape_leaves_word_projection_unasked() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:533
    /// Test: incomplete alternatives cannot prove absence; carried (promise 1).
    fn incomplete_alternatives_cannot_prove_absence() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:556
    /// Test: programs share a clause and reset its answer for a new file version; carried.
    fn programs_share_a_clause_and_reset_its_answer_for_a_new_version() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:580
    /// Test: the projection keeps codes outside the dense prefix; carried over a local tree mock.
    fn projection_keeps_codes_outside_the_dense_prefix() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:597
    /// Test: a partial read leaves no word or row in the next file; carried (promise 4).
    fn a_partial_read_leaves_no_word_or_row_in_the_next_file() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1336
    /// Test: an absent symbol matches the empty literal and keeps its identity; witness half carried.
    fn absent_symbol_matches_the_empty_literal_and_keeps_its_identity() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1348
    /// Test: a reserved reason has a spelling but never equals a literal with it; carried over `Intern::reserve`.
    fn reserved_reason_has_a_spelling_but_does_not_equal_a_literal_with_that_spelling() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1361
```

No test in `pair_summary` (4,168 lines with its sub-modules), `CS/pairs.rs`, `atoms.rs` or `first.rs`. No acceptance
scenario. The real proof is indirect: the linter parity suites (the same findings with the screen as without), run
through the lint images.

**Tastemaker.** No entry names screening. The executor crate's entries cover it: `crate-executor`
(`crates/ryo/tastemaker.toml:105`) and the two allowlists at `:31` and `:32`.

## 4. What changed between them

- **Added on the tip: the whole concept** (6,882 lines, 271 public items). It came in with the vector engine,
  which lived in `crates/engine/benches/vec` (first commits on these paths: `21fb355070`, `a03d81f133`,
  "Separate the vector planner and executor from the Python host") and was moved to `crates/ryo/crates/executor/src`
  by `f2869d1f74` ("renames only"). `git log` on the screening paths, both homes: **120 commits**.
  The ones that shaped the interface:
  - `aeef47577d` "Bind shared literal globs and certified pair decisions on the typed plan" and
    `cabb17e1ad` "Use one pair evaluator for bound roots and certify their exact locations": the certificate path.
  - `dca7507469` "Reuse file prerequisite clauses across programs and read the existing kind bitmap".
  - `909735c97a` "Remove the empty-answer verifier from pair screening" (perf row 11).
  - `d6de8581df` "Prepare one merged file screen per admitted program set and visit its roots once".
  - `3be7fb5185` "Use the numbered field lists and share one distinct-word scan between both screens".
  - `4b6cf1c93b` "Fill a relation the first time a witness or a step loads it for the file" (row 12), after
    `1cfebbdfe3` "Fill a file's relations in two steps: the screen's before it runs, the rest for the survivors" was
    tried and reverted (`d0b8ea76b6`).
  - `9b9ccf7e3b` "Screen the project-layout and executable-permission witnesses on the file's own rows":
    the reach into `Layout` and `host_columns`.
  - `b5804c7789` removed unread counters and debug audits from these files.
- **Removed:** main's per-operator presence contract went with `c46607e439` ("the old operator contract
  .. go"); `NodeMove` with `861c7de10e` ("the old executor goes"); `gate_rules` with `ff4533b99a` (
  "the old engine arms are deleted"). The tip does the applicability gate in the driver
  (`X/check_session.rs:1161-1171`) and per-step emptiness in `X/finish/{emptyprop, known}.rs`.
- **Changed:** nothing carried over; the tip's screen is new code beside the deleted precursors, not a change of them.
- **Lost that should not have been:** `PresenceMask` / `InputMask` / `RowFailure`: a designed per-operator contract
  ("Which inputs must have a row in a file for an operation to answer any row there") deleted because nothing read
  it, while the tip re-derived the same knowledge a third time in `Builder::step` (`pair_summary.rs:1335-1622`).
  Its home is operators' `Gate` (`AllOf`/`AnyOf`/`Always`, `PreparedProgram::gate`), read by this crate at
  `prepare_screens` (decision 1).

## 5. The drafted public interface (explains every line of api.txt)

The 143 public listing lines include 84 declarations, 49 variants and 10 implementations. Build 139 exposes 271 items.

**Public items without an explicit consumer name in the other listings, probes or composition paths.**

- Execute receives `LocatedNodes` with a `NodeSet` and `LocationColumn` slice. It checks `occupancy` through
  `Occupancy` (including `Occupied`) before row layout and iterates the nodes (finish/session.rs:548-562).
- The file adapter supplies `ProjectionCoverage`, `Projected`, `NoRows` and `NoneMatched` through the ScreenFile
  results. The language adapter supplies `Unnumbered` in Offered (check_session/pairs.rs:80-88,175,230,246).
- `Clauses` and `WitnessRun` bound the SDK's two injected screen services. Its price callback accepts all witness
  families including `Logic`, `Fact`, `Exclusion`, `Schedule`, `Sets` and `Filename` (pair_summary/cost.rs:7-39).
- Independent preparation implementations return `Screens::empty()`.

**The calls.**

```rust
/// Prepares the call's screens before spread.
pub trait PrepareScreensUseCase: Send + Sync {
    /// Interns clause words before dictionary freeze and expands admitted ordinals through bound.bindings.
    fn prepare_screens(&self, programs: &Programs, requirements: &ScreenRequirements, bound: &BoundPrograms, admitted: &[RuleOrdinal], target: ScreenTarget<'_>, words: &mut impl Intern) -> Screens;
}
/// Screens one file in two passes, so rules that can find nothing are never run.
pub trait ScreenUseCase: Send + Sync {
    /// Before execute's fill: writes `Skip` or `Run` per rule from the tree, words and completeness only.
    fn contents<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
    /// After the fill: keeps every `Skip` and writes `Skip`, `Run`, `Absent`, `DeferredEmpty` or `ExactCandidate`.
    fn checks<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
```

- The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the
  dictionary. Expand admitted ordinals through bound.bindings and skip refused entries.
  `vocabulary` + `reader_declaration` (the language's words), `Checks::from_roots` -> `prepare_plans` (the witness
  program over every rule's plan steps, shared by step identity), `cost::arrange` (test order by fixed price, through
  the injected `Price`), `file_requirements` + `BoundSummary::bind` (the content clauses) and `Atoms::bind`. It reads
  the call's `BoundPrograms::{plan, reads, crossings, emit}`, `BoundPrograms::node(binding, step)` for a cut rule's
  crossing steps and its emit (build 139's `Bound.slots`; decision 12), `Crossing.bound` for `domain_steps`, and each
  node's `PreparedProgram::{gate, summary, call, inputs}` to combine its typed call with its inputs’ summaries.
  ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion.
  Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once.
  Publish a per-key initialization slot under the memo lock. Release the lock before compiling; reuse immutable results.
  PrepareScreensEnv supplies Price, Compare, Catalog, Description and Instruments through new in that order.
- Two calls per file, with execute's fill between them (M15). Execute passes the same `bindings`, `scratch` and
  `verdicts` to both; `verdicts[i]` answers `bindings[i]`; the caller allocates `verdicts` once per worker.
  - Test each distinct complete kinds/fields clause once per file, then each surviving word clause once per file stamp.
    Suppress contents exclusion on failed host reads and cuts. Early Skip requires a proved exclusion, no fact or
    named reads and known permission.
    Retain other candidates in scratch with Run until fill completes. Execute commits only when relevant unknowns are
    empty.
    Host read failure retains host rows and the refusal. Unknown permission prevents an early commit.
  - `checks`, after the fill: build 139's `screen.exclude` then the exact roots (`:1286-1305`), through the injected
    `WitnessRun`. A rule already `Skip` stays `Skip` and is not screened again; it writes `Skip`, `Absent`,
    `ExactCandidate` or `Run`. `read_in_part` also holds the fill's partial reads (`:1235-1273`).

**What must be handed in: the file, per file.**

```rust
/// The file being screened, implemented by execute, so the screen reads one file without knowing how it was filled.
pub trait ScreenFile {
    /// The tree type; static, so no tree call is virtual (build 139: `tree: &l::NodeTable`).
    type Tree: TreeRead;
    /// The file's syntax tree.
    fn tree(&self) -> &Self::Tree;
    /// The file's bytes, for text tests (build 139: `bytes: &[u8]`, SourceContains).
    fn source(&self) -> ByteSlice<'_>;
    /// The file's path, for globs and captured paths (build 139: `path: &str`).
    fn path(&self) -> SourcePath<'_>;
    /// Whether the parse was whole or recovered (build 139: `recovery == Recovery::Whole`, check_session.rs:1280).
    fn parse(&self) -> ParseRecovery;
    /// One word per tree position, when a rule asked for words.
    fn words(&self) -> PositionWords<'_>;
    /// Which projections are complete (build 139: the `Demand` at check_session.rs:1179-1183).
    fn complete(&self) -> Completeness;
    /// The relations read in part, whatever the cause; never fills (build 139: `said` / `partials`, recovery, permission).
    fn read_in_part(&self) -> &[Relation];
    /// Whether a relation has rows, without filling it (build 139: `packet.has_rows`).
    fn rows_known(&self, relation: Relation) -> RowsKnown;
    /// The filled relation's reader, lent in place, so no column is copied.
    type Reader<'r>: TableRead + Copy where Self: 'r;
    /// Fills a relation on the first ask and lends it (build 139: `packet.columns`).
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>;
    /// Scans one word column in place until `test` matches, without filling (build 139: `packet.any_symbol`); a cell
    /// whose word has no number in the worker's dictionary is handed as its text (build 139: `CS/pairs.rs:247-252`).
    fn any_word(&self, relation: Relation, column: ColumnNumber, test: impl FnMut(ScreenWord<'_>) -> WordMatch) -> WordScan;
    /// A word's text in the worker's dictionary, for the regex, glob and captured-suffix tests (build 139:
    /// `&symbols[id as usize]` over `run.texts`, `pair_checks.rs:99-123`).
    fn test_text(&self, word: TextId, test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch) -> WordMatch;
    /// The current file's field-code vocabulary resolves field presence for this tree.
    fn field_words(&self) -> &[CellWord];
    /// Ordinary dictionary identity for literal membership and indexed positions.
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup;
    /// Whether the installed projection at this binding and crossing reads its origin domain.
    fn projection_domain(&self, binding: BindingNumber, place: FrontierPlace) -> DomainDemand;
}
```

The port replaces the language's `FileFacts` (which the plan sketch handed `screen`): the screen needs more than it
holds (which reads were partial, the host's and a project layout's rows, the completeness of the numbered projections,
a "has rows" probe that does not fill, the file's words as run numbers), and it carries `&mut dyn FactSource`, a `dyn`
the owner's rule keeps off the hot path:

```rust
/// The language's per-file facts, which `ScreenFile` replaces because the screen needs more than they hold.
pub struct FileFacts<'f> {  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:35
```

Execute implements it, over the worker's scratch, and holds the worker's dictionary layer itself, so no call of the
screen takes a store or a dictionary except `prepare_screens`. `facts` fills a relation the first time the screen asks
(row 12) and lends it as a `Copy` reader over execute's store-table copy (M16, section 5n). It answers the host's rows
and a project layout's rows itself, so the screen does not know `host_columns`, `Layout` or `supplied_permission`. Node
cells arrive as this file's `Position` and Symbol cells as `TextId`s of the worker's dictionary (`any_word` hands an
unnumbered cell as `ScreenWord::Text`, tested directly and never kept, as build 139's `run.ids.get(subject)` miss at
`CS/pairs.rs:249-251`); `test_text` scopes a spelling borrow for the tests that need it; a foreign node, a
relation not requested or one answered in part is `Facts::Unknown`, and the screen never excludes on it.
`read_in_part` lists every relation read in part in this file, whatever the cause (the provider, a failed read,
unknown permission, the parse's recovery); a rule reading one is never `Skip` (`CS/pairs.rs:323`), a file with any is
never `ExactCandidate` (`X/check_session.rs:1301`). `rows_known`, `read_in_part` and `any_word` never fill. `words()`
holds
one word per tree position, indexed by `Position` (`SyntaxText::at`, `pair_checks.rs:147`, `:583`): literal positions
and certificates need the position; the distinct scan stays in `ScreenScratch`. Calls are per file, per relation or per
column; no reader is built per cell and no borrow of the store outlives a call. The one per-cell step behind the
contract is `any_word`'s closure, inlined in execute's loop as build 139's closure is. Every answer is an enum, never an
`Option` (owner: "optional is moronic"): `PositionWords { Projected(&[TextId]), NotProjected }` (build 139:
`provider.projects_words.then_some(provider.text.as_slice())`, `check_session.rs:1286`), `RowsKnown { Rows, NoRows,
Unknown }` (`packet.has_rows`, `packet.rs:296`: unknown when not requested, not yet filled or read in part),
`WordScan { Matched, NoneMatched, Unknown }` (`packet.any_symbol`: unknown when not filled, read in part or not a
Symbol column).

**The swappable parts** (handed to the use cases through `new`):

```rust
/// The cost order of the witness tests (build 139's `cost::arrange`), swappable so another order can be tried.
pub trait Price: Send + Sync {
    /// Orders one compiled program's tests, keeping every test.
    fn arrange(&self, program: &mut WitnessProgram);
}
/// The contents pass, swappable through `new`.
pub trait Clauses: Send + Sync {
    /// Same meaning and arguments as `ScreenUseCase::contents`.
    fn contents<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
/// The checks pass, swappable through `new`.
pub trait WitnessRun: Send + Sync {
    /// Same meaning and arguments as `ScreenUseCase::checks`.
    fn checks<F: ScreenFile>(&self, screens: &Screens, bindings: &[BindingNumber], file: &F, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
```

`ScreenUseCaseImpl` sends `contents` to `C::contents` and `checks` to `W::checks`. `PriceService`, `ClausesService`
and `WitnessRunService` are the crate's own implementations, each taking the kit.
Private service tests exercise PriceService, ClausesService and WitnessRunService directly.
External Price supplies family costs to WitnessProgram::arrange_by. The recursive schedule visits exact outputs first,
then positive roots, compacts reachable tests and groups them. External Clauses and WitnessRun can call
Screens::contents
or Screens::checks on matching binding and verdict slices. Both write proofs in the supplied scratch. A strategy can
leave a binding Run without making a proof.

**What comes out.**

```rust
/// The screen's answer for one rule on one file, so execute knows whether to run it.
pub enum Verdict {
    /// Provably no row; execute answers it empty.
    Skip,
    /// May find rows; execute runs it.
    Run,
    /// Rows only through inputs carried from other files.
    Absent,
    /// Proposed nodes; execute checks layout before preparing rows and late coverage before publishing.
    ExactCandidate,
    /// Proposed empty result pending execute’s late coverage check.
    DeferredEmpty,
}
```

- A committed Skip answers empty. Retain other candidates in scratch with Run until fill completes. Execute commits only
  when
  relevant unknowns are empty.
- `Run`: evaluate it.
- `Absent`: a cross-file rule; `ScreenScratch::absent(rule) -> &[Presence]` says, per carried input, whether this file
  has none (build 139: `b.absent`, written at `CS/pairs.rs:336-346`, read by `CS/frontier.rs:93`). When every input is
  absent, return DeferredEmpty pending late coverage.
- Screen offers exact nodes for projected words on an eligible whole, uncut binding. Execute checks layout before
  preparing rows and late coverage before publishing.
  Use located(&screens, binding) for each emit.
- `LocationColumn { File, Span, Node }` is build 139's type. `NodeSet<'a>` is an opaque borrowed set of positions with
  `iter` (each `Position` once) and `occupancy -> Occupancy { Empty, Occupied }`, replacing build 139's `&[u64]` bit
  mask and `pair_checks::each`, so no layout word crosses.
- Counters build 139 printed: `Screens::requirement_programs` and `ScreenScratch::literal_positions`, read by execute
  into its counters.

**The types.** `ScreenRequirements` (opaque, `Default`, `Send + Sync`) is the requirement cache of one loaded `Programs`
(decision 9). `ParseRecovery { Whole, Recovered }` answers `ScreenFile::parse` (decision 15). `ScreenLanguage<'a> {
language: LanguageNumber, kinds, fields, words, relations: &[RelationOffer] }` and `RelationOffer { relation, offered:
Offered { numbered: Numbering, expands: Expansions, available: Availability, absent: Presence } }` replace
`first::Vocab` and `first::Language`, filled by the caller from the language contract (build 139: `Source::{kinds,
fields, source_words, numbered_projections, expands, available, absent}`). `Completeness { kinds, fields, words:
ProjectionCoverage }` is build 139's `pair_skip::Demand` in the meaning the driver gives it at
`check_session.rs:1179-1183` (which numbered projections the provider certified complete). `Facts<R> { Rows(R), Unknown
}`. `Screens::asked_first` gives the relations to fill in one provider call before the screen runs (perf row 24),
computed once at preparation. RuleOrdinal indexes admissions, BindingNumber indexes the expanded roots and verdicts.

PrepareScreensEnv supplies Price, Compare, Catalog, Description and Instruments through new in that order.
The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the dictionary.
`ScreenScratch` (`Default`) is one per worker and `Screens`: it takes everything mutable out of build 139's `Program`
(`RefCell<Scratch>`),
`LiteralPositions`, `AtomAnswers`, `FileSymbols` and `FileSummary`, cleared for each file, and `SymbolMatches` (the
pattern answers in 4096 tagged slots), kept across the worker's files as build 139's `pattern_cache`
(`check_session.rs:913`;
decision 11); it keeps each relation's `read`/`answered`/`complete` flags but no cells.

**What is not public.** All 271 build 139 items (listed by module in api.txt `# NO LONGER PUBLIC`): the screen's
algebra (`Domain`, `Need`, `CellTest`, `Builder` and its 32 methods), its compiled form (`pair_summary::Program`,
`Certificate`, `Fact`, `Summary`), the per-file machinery (`pair_checks::*`, `FileSummary`, `Projection`, `Clauses`),
the driver-facing types (`Checks`, `Retained`, `Atoms`) and `first::*`. The point type `ScreenPoint` is private. On
main, the three `presence` items go to `domain/operators` (decision 1), not to this crate.

| Side | Public items in the concept | After the draft |
|---|---|---|
| main `f4ae3bd802` | 0 (3 precursors in `execution_domain`, unread) | precursors to operators |
| build 139 `2a207464c` | 271 (19 files, 6,882 lines without tests) | all private |
| draft | **84** (+49 variants, +10 impls) | |

The §1.4 control targets are at most 1,455,145,815 Ir and 350,349 File::pass calls remaining on fastapi.
Price the tree bitmap and screen filter together. The 24,230 survivors out of 517,902 follow the pair checks.
Hold findings and replay receipts equal. The §4.4 shared preparation makes 412 requirement_bindings at every
worker count on fastapi. Keep the §2.6 per-rule step split and measure remaining SharedSteps::append calls.

### 5u. Domain pattern

- **nu-hex 0.4.0** (tm-entries.md 5b): `src/domain/screening/` is a concept. Its interface `Screening` (crate-internal)
  holds the two pair decisions both use cases call: `pairs` (at `prepare_screens`: the certified pair decisions of one
  `ScreenLanguage`, or of the unclaimed files, read from the call's bound plan) and `verdict` (per file: one file's
  `Verdict` from its `Occupancy`, `Presence` and the prepared pairs). `ScreeningService` is stateless; both use cases
  call it statically. Values live in `screening/{node_set,screen_scratch,screens}/value.rs`. Callers: the two use
  cases; crossed once per language (`pairs`) and once per file (`verdict`); fixture: the real service over a three-rule
  `Programs`; no `Option`, no bare primitive.
- The listing names the domain contracts by their current names: `Tables`, `Lookup`, `Intern::reserve`.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-screen`, `nu-hex-screen`,
`idiomatic-rust`;
tm-entries.md):
rows V3, V17, V33, V52, V58, V79 of tm-entries.md section 5.15.

- **Two use cases** (`use-case-methods`, V33): `PrepareScreensUseCase::prepare_screens`, with `ScreenTarget` telling a
  language's screens from the unclaimed files'; `ScreenUseCase` with its two passes, generic over the file `F:
  ScreenFile`.
- **Full paths** (`import-directions`, entry `directions-root`, V17): the traits are
  `ryo_screen::inbound::use_cases::<dir>::interface::*`, the structs
  `ryo_screen::inbound::use_cases::<dir>::use_case::*`; the crate root re-exports types only.
- **Implemented by use-case structs** (`use-case-declares`, V52): `PrepareScreensUseCaseImpl<E: PrepareScreensEnv>` and
  `ScreenUseCaseImpl<C: Clauses, W: WitnessRun, I>` (form A), built by the edge; no data type implements a use case.
- **`ScreenFile`** (V58): execute implements it per file, so it cannot be a port of this crate (its adapter would
  have to live here); it is a value trait in the screen use case's `types.rs`, named for what it is.
- **No bare bool or tuple** (V3): `any_word`'s test takes a `ScreenWord { Known(TextId), Text(TextBytes) }` and
  answers `WordMatch { Matches, Misses }`; `NodeSet::occupancy ->
  Occupancy
  { Empty, Occupied }`;
  `ScreenScratch::absent -> &[Presence]`; `located` yields `LocatedNodes { columns, nodes }`; `Completeness`'s three
  fields are `ProjectionCoverage { Complete, Partial }`; `Offered` is `Numbering`, `ryo_relations::Expansions` (the
  catalog's word for build 139's
  `expands`), `Availability`, `Presence` (`ryo_tree::Presence`, re-exported: one definition, L69);
  `ScreenLanguage.relations: &[RelationOffer]`.
- **Behaviour values** (V79): `NodeSet`, `ScreenScratch`, `Screens` keep their inherent calls in their `value.rs`.

**Files.**

- `src/inbound.rs` (mod lines)
- `src/domain.rs` (mod lines)
- `src/domain/screening/screen_scratch.rs` (mod lines)
- `src/domain/screening/screen_scratch/value.rs` holds the value and its operations.
- `src/domain/screening/screens.rs` (mod lines)
- `src/domain/screening/screens/value.rs` holds the value and its operations.
- `src/domain/screening/pattern.rs` (mod lines)
- `src/domain/screening/pattern/value.rs` holds the value and its operations.
- `src/domain/screening/screen_requirements.rs` (mod lines)
- `src/domain/screening/screen_requirements/value.rs` holds the value and its operations.
- `src/domain/clauses/file_skip.rs` (mod lines)
- `src/domain/clauses/file_skip/value.rs` holds the value and its operations.
- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types (no use case).
- `src/inbound/use_cases.rs`: `pub mod prepare_screens; pub mod screen;`.
- `src/inbound/use_cases/prepare_screens.rs` (mod lines), `prepare_screens/interface.rs` (`PrepareScreensUseCase`),
  `prepare_screens/use_case.rs` (`PrepareScreensUseCaseImpl`), `prepare_screens/types.rs` (`ScreenTarget`,
  `ScreenLanguage`, `RelationOffer`, `Offered`, `Numbering`, `Availability`), `prepare_screens/use_case_test.rs`.
- `src/inbound/use_cases/screen.rs` (mod lines), `screen/interface.rs` (`ScreenUseCase`), `screen/use_case.rs`
  (`ScreenUseCaseImpl`), `screen/types.rs` (`ScreenFile`, the value trait execute implements; `Verdict`,
  `Completeness`, `ProjectionCoverage`, `Facts`, `PositionWords`, `RowsKnown`, `WordScan`, `WordMatch`, `ScreenWord`),
  `screen/use_case_test.rs`, `screen/use_case_test/fixtures.rs` (a small `ScreenFile` for the tests).
- `src/domain/screening.rs` (mod lines), `screening/interface.rs` (`Screening`) (nu-hex 0.4.0, concept 0.2.0,
  PATTERN.md), `screening/service.rs` (+ `service_test.rs`): `ScreeningService` and `impl Screening for
  ScreeningService`, the pair decisions both use cases call; the compiler, evaluator and clauses it composes are
  fourteen crate-private concepts beside it (section 5x); `screening/types.rs` (`LocationColumn`, `LocatedNodes`,
  `Occupancy`); values `src/domain/screening/node_set.rs` (mod lines) + `node_set/value.rs` + `node_set/value_test.rs`
  (`NodeSet`), the same
  for `pattern` (`Pattern`, `Matcher`: a comparison prepared by the owner), `screen_requirements`
  (`ScreenRequirements`), `screen_scratch` (`ScreenScratch`) and
  `screens` (`Screens`).
- No error type: neither use case can fail (no `errors.rs`).

### 5x. The screening split into concepts

Build 139's screening code (pair_summary, its nine modules, pair_checks and its two, pair_skip: about 5,000 lines) is
split into crate-private concepts so each file is within the 400-line budget of `idiomatic.arch/file-length`
(max-lines 400, the shared rule block). Each concept follows PATTERN.md: `interface.rs` with one `pub(crate)` trait,
`service.rs` its implementation, `types.rs`, values in their directories. Three are public ports, injected through the
use cases' `new`: `price` (`Price`, `PriceService<I>`), `clauses` (`Clauses`, `ClausesService<I>`), `witness_run`
(`WitnessRun`, `WitnessRunService<I>`); the other twelve are crate-private unit services and take no kit (PATTERN.md
section 9 rule 1). `screening` is the orchestration both use cases call and composes the rest:

```text
idiomatic-sh-ryo-screen/src/domain/ # the concepts the two use cases compose
├── screening/                # Screening: the pair decisions (pairs.rs 393-426, reader_run.rs 12-42, first.rs 48-50); types: ids, inputs;
│                             # value pattern/ (regexes.rs: a comparison prepared by the owner, decision 8)
├── summarize/                # Summarize: Builder's core (pair_summary.rs 240-529); value summary/ (154-239)
├── atoms/                    # Atoms: native, base, symbol, literal, matching, regex, number (530-745)
├── filters/                  # Filters: same_row, filter, file_test, file_guard, in_branch (746-1055)
├── selections/               # Selections: select, at_distance, ordered (1056-1334); Builder::step's language-aware arms
│                             # (1347-1442, 1470-1481, 1484-1597; L47, L73)
├── compile/                  # Compile: choices .. prepare_roots (1622-1892); service_test.rs holds the compiler case table
├── optimize/                 # Optimize + collections/passes/{compact, groups, paths, patterns, precheck, project}/item.rs
├── price/                    # Price: arrange, omit (cost.rs 207-323, less `Meter`, `Sample` and the switch-reading `omitted`); types (1-107, `TestPrice`); value schedule_plan/ (108-206)
├── projections/              # Projections: base, fact_projection, group, required_facts (exact.rs 63-314)
├── predicates/               # Predicates: predicate, below, above, select, captured_suffix (315-587)
├── guards/                   # Guards: guards, possible_rows, Exclusion (588-712, 1026-1061)
├── certify/                  # Certify: prepare (713-1025), composing projections, predicates, guards
├── evaluate/                 # Evaluate: the file pass (pair_checks.rs 377-618); types (1-171); collections/domains/{tree, logic,
│                             # axes, rows, text, fact}/item.rs, the six families of nodes_miss's `Domain` arms (669-1162;
│                             # counts.rs with tree, witness.rs with axes)
├── witness_run/              # WitnessRun: SharedAtoms, Program::{selected_columns, evaluate} (1163-1330)
└── clauses/                  # Clauses: Clause, ClauseList, Skip, values (pair_skip.rs 1-251); values bound_summary/ (252-372), projection/ (373-422), file_skip/value.rs (flat clauses)
```

`nodes_miss` (pair_checks.rs 654-1162, one 509-line function) is split by its `Domain` arms into the six items of
`evaluate/collections/domains/`, each under 120 lines, behind one `DomainsItem` dispatch. `OptimizeService` runs build
139's passes in build 139's order, at the call sites in `prepare_plans` (`pair_summary.rs:1768`, `:1775`). moves.tsv
carries one row per part with its line range; tests.tsv sends the content-screen tests to `clauses/service_test.rs`, the
witness tests to `evaluate/service_test.rs`, the compiler case table to `compile/service_test.rs`. Build 139's names
that clash with the contract's are renamed (decision 14): its struct `Clauses` is `ClauseList`, `cost::Price` is
`TestPrice`, and the compiler concept is `compile`, so `WitnessProgram` names only the public compiled program.

### 5j. Injection

Owner: dependency injection "makes testing so much easier". PATTERN.md rule 3: long-lived collaborators go in at `new`
as generic parameters (form B for preparation); `dyn` only at a boundary crossed once per call or file; per-worker
state is made from an
injected factory into the worker's scratch; a method takes only what it acts on; only edges name concrete types.

- The screen takes no store. The worker's dictionary layer is per-worker state: execute's per-file view, which
  implements `ScreenFile` over the scratch and fills on first use behind `&self`, holds it. The one lend is
  `prepare_screens(.., &mut impl Intern)`, within that one call, never kept (PATTERN.md section 7; decision 7).
- PrepareScreensEnv supplies Price, Compare, Catalog, Description and Instruments through new in that order.

### 5n. Hot data stays in the store

Owner: hot data is never copied outside the store "bc we're DIing the store around". The screen reads the copy build
139 makes for it (`packet.columns` into `WitnessTables`, `check_session/pairs.rs:281-297`;
`reader_run/packet.rs:355-392`:
node cells stripped of the file number, closed terms interned on the copy); execute's per-file view writes that copy
into a store table with `TableWrite::column` and `facts` lends its reader (`type Reader<'r>: TableRead + Copy`). The
screen reads it by cursor (`TableRead::column`, `ColumnRead::at`) as every caller of a table does; `ScreenScratch`
holds no cells. Execute keeps each filled table in a slot that never moves once filled (one slot per relation, set
once), so a reader of an earlier relation stays valid while a later fill writes the store (the table contract's A5:
`Tables::read<'t>(&self, &'t Table) -> Reader<'t>` borrows the table, not the store; domain/table/spec.md section 8).
On first filtered Fact access index positions by relation, column and value over the lent reader (pair_checks.rs:1132).
Reuse for other filters and clear on file change. Read allowed cells by cursor.

Where build 139 copies a relation's columns for the screen:

```rust
/// Reserves the column copy build 139 makes for the screen (355-392); execute writes that copy into a store table.
                dst.0.reserve(table.rows);  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:355
```

- Enforced by: the shape (`Reader<'r>: TableRead + Copy`), the api.txt gate, Tastemaker `no-cell-copies` (tm-entries.md
  section 6: no `Vec<CellWord>` here), and the tests `a_screened_relation_is_read_in_place` and
  `screen_crossings_equal_the_cells_read` (section 6); the gate (gate-nocopy.md) decides the cost.

### 5L. Leaks

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- Which relations the engine reads from the tree itself is the catalog's answer (`Catalog::tree_reading`,
  domain/relations 5L), never a match on the relation's name: moves.tsv rows 35, 45 and 77 (the callers in pair_skip.rs
  and pair_summary.rs ask `nodes`/`edges`) carry the rewrite, each row's note giving the lines as the builder writes
  them.

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) cover this crate.

- **`CALLS` `Description`** (dataflow.md D17): build 139's pair screen skips engine relations by `class_of` (executor
  check_session/pairs.rs:87, moved to `prepare_screens`); the listing's CALLS comment names it.

### 5r. Review findings that shaped the listing

Each holds now (the contract review, the adversarial review):

- **Two passes (M15):** `contents` and `checks`, execute's fill between them (section 5, the calls).
- The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the
  dictionary.
- Test each distinct complete kinds/fields clause once per file, then each surviving word clause once per file stamp.
- **The witness copy stays out of the scratch (M16):** section 5n.
- **Every concept has its service (D3):** `optimize/` has `OptimizeService` (section 5x).
- **Tests:** `shared_screens_answer_alike`, `prepare_builds_and_screen_builds_nothing`,
  `the_contents_pass_reads_no_fact_and_its_skips_stand`, `screen_crossings_equal_the_cells_read` (`tests/crossings.rs`,
  PATTERN.md section 8 layer 4).
- **Work order:** the gate is two commands, `landing-gate.sh` step 4 and `price-root-split.py` with `PRICE_BY_CRATE=1`;
  the test-list command reads tests.tsv by its absolute path and keeps only rows whose destination is in the crate; the
  listing row compares full rustdoc signatures; tests run without feature flags; `tests/parity.rs` uses the
  fixture `ScreenFile`.

The owner prepares only successful bound.reads(binding) entries, using bound.cut(binding) and the matching
bound.crossings(binding) entries. It classifies all lexical candidates in one IdentifierTest::classify call with
equal-length input and output. Each distinct clause intersects prepared kinds with file.tree().kinds_present() and
ORs the field intersection once per file. Clause Fields/Words add to binding demand, including independent Render.
The worker checks partials before consulting or filling a relation. Project witnesses map unavailable to Unknown and
known empty to zero rows. The worker scopes each dictionary lookup or interning operation around the one dictionary.
Stable table handles allow an earlier reader to survive a different relation’s first fill.

Execute reads both last-file deltas once. Recovered files and deferred exclusions contribute zero distinct_pairs.
Count other Whole bindings before the all-roots check. Count only new indexed positions on demand, zero for no demand.
Each pass calls Instruments::outcome using the types.rs OutcomeName constants run, absent, skip, exact_candidate and
deferred_empty. Only execute counts committed skipped and certified results.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| the 4 content-screen tests (`a_missing_shape_leaves_word_projection_unasked`, `incomplete_alternatives_cannot_prove_absence`, `programs_share_a_clause_and_reset_its_answer_for_a_new_version`, `projection_keeps_codes_outside_the_dense_prefix`) | `X/pair_skip.rs:533-597` | **carried** as unit tests inside the crate; the last supplies the five field codes through a local TreeRead mock |
| `a_partial_read_leaves_no_word_or_row_in_the_next_file` | `X/pair_checks.rs:1336` | **restated** over ScreenFile and scratch across files |
| `reserved_reason_has_a_spelling_but_does_not_equal_a_literal_with_that_spelling` | `X/pair_checks.rs:1361` | **restated** over `Intern::reserve` |
| `absent_symbol_matches_the_empty_literal_and_keeps_its_identity` | `X/pair_checks.rs:1348` | the symbols sheet restates its dictionary half; the witness half is **restated** here |
| main's `syntax_applicability_skips_only_gated_rules_and_names_the_reason` | `core/.../service_test/gating/test.rs:260` | not this crate's: applicability stays in execute (decision 5) |
| the screen never changes a finding: for every case of the linter suites, findings with the screen equal findings with every verdict forced to `Run` | none on build 139 (only the whole-run parity; `VEC_PAIR_FULL` only stops omitting test families) | **new**, `the_screen_never_changes_a_finding` (`tests/parity.rs`) |
| a `Verdict::ExactCandidate` case table: the certified rows equal the evaluated rows | none (the certificate has no test on build 139) | **new**, `answered_rows_equal_evaluated_rows` |
| `a_screened_relation_is_read_in_place`: over a local ScreenFile lending preallocated test cells through a local TableRead at N and 4N, the screen makes no allocation that grows with N (`dhat` heap counts, L2) and `facts` is called at most once per relation per file | none | **new**, `tests/allocations.rs` |
| the `ScreenFile` guards: `Facts::Unknown` never yields `Skip`; a rule reading a relation in `read_in_part` is never `Skip` and a file with any is never `ExactCandidate`; `rows_known`, `read_in_part` and `any_word` never fill | none (build 139's partial-read guards are untested) | **new**, `unknown_facts_never_skip`, `a_partial_read_never_skips_nor_answers`, `contents_uses_only_prefill_reads` |
| the prepared clause accepts the matching file word and excludes a complete nonmatch using IDs supplied by local mocks | none | **new**, `prepared_clause_matches_the_file_word` |
| Two workers borrow the same Screens and answer alike | none | new: `shared_screens_answer_alike` |
| the two passes: `contents` reads no fact and its `Skip`s stand after `checks`; the pair answers equal build 139's `FileSummary::excludes` then `Checks::exclude` | none | **new**, `the_contents_pass_reads_no_fact_and_its_skips_stand` |
| crossings: over a fixture `ScreenFile` lending a counting reader (local TableRead and ColumnRead mocks), `owned_cell` is 0 and `fact_cell + fact_at` equals the cells the screen reads | none | **new**, `tests/crossings.rs` |
| the witness compiler (`pair_summary.rs` and its sub-modules, 4,168 lines: `prepare_plans`, `Builder::step`, `exact::prepare`) | none on either side | **new**, `witness_compiler_case_table` |
| a reused scratch keeps none of the last file's per-file state, and a second file reuses the pattern answers per `TextId` | none | **new**, `a_scratch_keeps_no_file_state_of_the_last_file`, `a_second_file_reuses_the_pattern_answers` |
| Grouped pattern reuse and per-program target reuse | regexes.rs and Program.requirements | new: `a_grouped_pattern_binds_once`, `requirements_computed_once_per_rule_and_language` |

## 7. Perf gains it carries

Every row of `perf-gains.tsv` whose crate column names `application/screen` (10 rows), and what in the draft keeps it:

| Row | What | Measured (from the tsv) | State | What in the draft keeps it |
|---|---|---|---|---|
| 11 | empty-answer verifier removed from screening | pairs equal to the old binaries; CPU not reported | live | Only the early Skip is final. Execute commits candidates after checking late coverage. |
| 19 | pair screen across session | evaluated pairs 557,238 to 199,111 | live | The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the dictionary. |
| 21 | grouped globs and word decisions | 57.226 to 36.237 CPU-s | live | Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once. Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported scopes. |
| 26 | exact keyed probes; frozen emptiness bit; entry tests cached | probes +4.00% dagster | lost | nothing to keep; the screen decides from what the producer reports at run time: `rows_known` and `facts` |
| 28 | pair decisions for two more languages | hono 19,716 -> 4,196 pairs; 1.176 -> 1.021 | live | `ScreenLanguage` is data from the language contract; no language-specific path; `Catalog::tree_reading` classifies SYNTAX as Nodes and CHILD as Edges |
| 29 | first-half tests ordered by cost | Django 9.93 -> 8.91 | live | the order is fixed inside `Screens` at preparation (`Price::arrange`, build 139's `cost::arrange`, a fixed price per family); the per-file passes never look a cost up |
| 35 | step summaries decide pairs | Django 11.60 -> 9.10; preparation 1.0-1.4 -> 0.045-0.05 CPU-s; pairs asked Django 175,831 -> 111,944 | live | `prepare_screens` reads the steps of the call's bound plan (shared by `PlanNodeId`): `PreparedProgram::{gate, summary}` for the operator's part, `PreparedProgram::call`/`inputs` for each node (`Builder::step` needs both, `pair_summary.rs:1335-1341`) |
| 38 | empty-run propagation | Django 16.28 -> 14.34 | live | **execute's, not this crate's** (`X/finish/emptyprop.rs`, `known.rs`); `Verdict::Run` puts no constraint on it |
| 46 | engine in `crates/engine`: needs, skip terms | Django 36.0 -> 19.9 | lost | B133's scan contract promised "every program whose anchor occurs in the file runs"; that promise is this crate's two passes |
| 49 | requirement cache | 5,110 to 552 | live | ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion. |

Also carried, though the tsv assigns it elsewhere: row 12 (fill on first use) needs `ScreenFile::facts` to fill on the
first ask and `rows_known`, `read_in_part` and `any_word` never to fill; row 24 (one provider call per file) needs
`Screens::asked_first`. Upgrades §4 shares the frozen set; §1 rejects safe candidates before pair checks.

**Where each gain's change lands.** Inside this crate alone: row 11 (`909735c97a`, no verify call), row 29 (cost order,
inside preparation), row 49 (the requirement cache, found or made at preparation, decision 9), row 28 (`37a19687e`, the
languages arrive as `ScreenLanguage` data), row 26 (its probes and frozen bit would be private changes), and
`dca7507469` (clauses shared across programs), `d6de8581df` (one merged screen per admitted set: what `prepare_screens`
builds), `3be7fb5185` (one distinct-word scan for both passes, private here) and `aeef47577d`/`cabb17e1ad` (the
certificate path, behind `Verdict::ExactCandidate`). Across crates: row 12 (`4b6cf1c93b`: execute's per-file cache
behind
`ScreenFile::facts`, operators' `PlanInputs::facts`, the language's fill), row 13 (programs, symbols, operators, screen,
store, scheduler), row 21 (operators' bound predicate, symbols, screen), row 35 (plan's step shapes, operators' step
summary, screen), and `9b9ccf7e3b` (the project-layout and permission witnesses: the screen side is here, the rows come
from execute's port).

## 8. Benchmarks that cover it

- **The lint images** (`vec`, `vec_ts`, `vec_rust`, `tm`; `crates/ryo/crates/executor/benches/lint_image`) run the
  screen end to end through the SDK and name nothing here. With the screen switched off, CPU rises about 30% on fastapi
  and dagster and 14% on the Tastemaker check (screening is 9 to 13% of CPU;
  `ryo-poc-evidence:build/ports/stage2/discovery-inputs/review-performance.md:24`;
  measured on the probe branch, section 11).
- **Counters.** Build 139's driver `Clock` (`screen`, `bound_proofs`, `bulk_screen_files`, `exact_inputs`, `skipped`,
  `certified`, `literal_positions`, `requirement_programs`) is printed as one `CHECK_SESSION` line (`CS/replay.rs:278`)
  and read by scripts in the evidence repository (`build/redo-lowering/scripts/pay-screen.sh`, `pair-stages.sh`,
  `pay-probes.sh` and others found by `grep -l CHECK_SESSION`). Execute counts verdicts by kind and reads
  `distinct_pairs`, `literal_positions` and `requirement_programs` from this crate, so the printed names stay.
- **Diagnostics.** Build 139's `pair-diagnostics` feature (`crates/ryo/crates/executor/Cargo.toml:50`) and the switches
  `VEC_PAIR_METER`, `VEC_PAIR_TRACE`, `VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP` (`pair_summary.rs:1711`, `:1772`,
  `:1877`; `cost.rs:244`) stay behind with build 139. The phase clock becomes the `screen.prepare.*` points;
  `Meter`/`Sample` and `const PROFILE` are dropped (moves.tsv rows 3, 31, 39, 43, 56, 65); the PAY counts are measured
  out of process by crate.
- **Parity and pair counts** in the landing gate (step 4, `build/ports/landing/landing-gate.sh:18-19`, timing pairs)
  and the parity counts measure the screen's effect but name no type.
- **The crate bench.** `benches/performance.rs` drives both use cases and the three injected parts through their public
  `new` with `InstrumentsOff` (brief.md item 6, BENCH).

## 9. Checks

IMPORTS: table, tree, symbols, relations, operators, plan, programs, language, measure
`measure` is imported because the crate's services take the injected kit `I:
ryo_measure::instruments::interface::Instruments` (PATTERN.md section 9).
CROSSED: per file

- Directions: application may import domain and outbound. `table`, `tree` (`TreeRead`), `symbols`, `relations`,
  `operators`, `plan`, `programs` are domain; `language` is outbound. It imports neither `execute` nor `project`
  (screen < execute < project). In the public signatures `table`, `tree`, `symbols`, `relations`, `operators`
  (`RuleOrdinal`), `plan` (`BindingNumber`), `programs` and `language` appear.
- Same-layer import: execute imports this crate, an application -> application edge, allowed when acyclic (decision 6;
  `check-graph.py`'s MAY); this crate imports no application crate.
- Layout words: none in a signature. Build 139's `&[u64]` masks (`exact_locations`, `selected`), `Rc<Vec<u64>>`
  (`Bits`), `FactColumn` columns and the `NodeTable` type are absent; nodes cross as `NodeSet` and `Position`.
- Crossing: `prepare_screens` per call per language; `contents` and `checks` once each per file (all rules of the
  file in one call); fact requests cross per relation and file. The tree is read through `TreeRead`: set calls
  (`ids_of_kind`,
  `ids_of_field`) dominate, but the witness walks call `parent_of` / `children_of` per node, as every tree kernel does;
  the type is fixed at compile time (`F: ScreenFile`), so no call is virtual. Fact cells are read in place through the
  reader `facts` lends (one call per relation per file, a cursor per column), or scanned in place by `any_word`.
- `TreeRead` (`domain/tree`) carries the reads the screen makes: `kinds_present` (one set of the kinds in the file,
  `pair_skip.rs:390`, walked by `KindsPresent::kinds`, L11) and `span_of` for an element's own `starts`/`ends`
  (`first.rs:49`; L13) on `TreeRead`; `decoded_of` and `embedded_segments` on its supertrait `ryo_tree::TreeText`, so
  `type Tree: TreeRead` reaches all of them.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; the outcome)

1. **Where each operator's screening meaning lives.** Example: `Builder::step` (`X/pair_summary.rs:1335-1622`)
   switches over every plan step a third time (after `Exec::step` and `Exec::schema`); main had the coarse form as a
   designed contract, `PresenceMask` (`AllOf`, `AnyOf`, `Always` per operator, `execution_domain/.../service.rs:219`),
   read by nobody and deleted at `c46607e439`. Why: one definition per operator; the operators crate (domain) cannot
   import the screen (application), so the description must be an operators type the screen interprets; operators
   rejects a per-operator `Screening` because build 139's `Builder` is language-aware (operators sheet 5a(3)).
   Outcome: operators' `Gate { AllOf, AnyOf, Always }` (main's `PresenceMask` restored) and `StepSummary { gate,
   columns:
   [ColumnOrigin] }` carry the operator's part, read through `PreparedProgram::{gate, summary}`; the screen
   keeps its witness algebra (`Domain`, `Need`) and the language-aware arms (selects over kinds, fields, words,
   patterns), Union witness combination and Antijoin rejected filters private, reading each node's typed call and
   inputs through `PreparedProgram::call(node)` and
   `PreparedProgram::inputs(node)`. A new operator is screened by declaring its meaning in its own folder.
   Accepted (owner: accept all picks for now).
2. **Certificate publication.** Screen reports exact nodes when Whole, projected and uncut with no known partials.
   Execute tests the actual binding layout before preparing rows, then commits exact or deferred empty results only
   with complete late coverage. Otherwise it evaluates the binding (check_session.rs:1301,1534). Made, reading of code.
3. The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the
   dictionary. mechanism, owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat"
   (upgrades §4).
4. **How many calls per file.** Example: build 139 runs two screens with the fill between them
   (`FileSummary::excludes` at `:1175`, the fill at `:1223`, `Checks::exclude` at `:1286`); a two-step fill was tried
   and
   reverted (`1cfebbdfe3`, `d0b8ea76b6`). Outcome: two calls, `contents` and `checks`, with execute's fill between them,
   as build 139 (mechanisms.md M15). One call with fills on demand is a later perf iteration. Accepted (owner: accept
   all picks for now).
5. **Rule applicability stays out.** Example: build 139 skips accepted-syntax rules on a rejected file in the driver
   (`X/check_session.rs:1161-1171`) and reports them as skipped with a reason; main did it in `core` (`gate_rules`,
   `gating/service.rs:90`). Why: it is a property of the rule and the file's parse, reported to the user ("skipped:
   syntax rejected"), not a proof about rows. Outcome: `Verdict` stays about rows; execute keeps the gate and its
   report. Accepted (owner: accept all picks for now).

6. **Same-layer imports.** Example: execute's `ScanEnv::PrepareScreens` and its `ScreeningPassService` over
   `ScreenUseCase` import this crate, application -> application; the plan's direction table
   allowed application to import domain and outbound only, while `checks/check-graph.py` allows it. Why: the screen is
   called from inside the file's lend, so execute must name it; the alternative is a port execute declares and this
   crate implements, a trait with one implementation. Outcome: same-layer imports are allowed when there is no loop,
   written into the plan's import rules; the graph stays acyclic (screen < execute < project). Accepted (owner: accept
   all picks for now).

7. Intern into the call dictionary before freeze; workers seed from that dictionary. Accepted, mechanism, D7 and
   upgrades §4.
8. Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once. Made,
   reading of the code, regexes.rs:28,83.
9. ScreenRequirements belongs to one loaded Programs. Each program locks its own target entries; count only insertion.
   This follows check_session.rs:65,134-142 (Made, reading of the code).
10. Publish a per-key initialization slot under the memo lock. Release the lock before compiling; reuse immutable
    results. Made, structure for shared preparation and cross-call reuse.
11. Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported
    scopes. Made, reading of the code, pair_checks.rs:95-128.
12. Map bound.node(binding, step); mark a dead origin only on projection_domain == Needed. Made, reading of the code,
    pairs.rs:341-344.
13. **What `screen.prepare.arrange` covers.** Example: build 139's phase "arrange" spans `cost::arrange` and
    `paths::compile` (`pair_summary.rs:1769-1775`). Outcome: `Price::arrange` only, entered by `PriceService`; the
    paths pass is optimize's, inside `screen.prepare_screens`. Made, classed structure.
14. **The moved names that clash with the contract's.** Example: build 139's struct `Clauses` (pair_skip.rs), its
    `cost::Price`, and a compiler concept named like the public `WitnessProgram`. Outcome: `ClauseList`, `TestPrice`,
    the concept `compile` (`Compile`, `CompileService`). Made, classed structure.
15. Whole includes the empty no-reader lend. Recovered syntax suppresses witnesses; resolve deferred candidates after
    fill. Made, reading of the code.
16. Test and probe collaborators are local. All tests are private and exercise screen alone. Accepted, owner D8:
    "crates should be self contained" / "you can just mock the fixutr".

The current file lends field_words by tree code; find resolves ordinary IDs and test_text tests spelling under a scoped
borrow.
Checks combines an origin absence only on DomainDemand::Needed. Execute bypasses contents on failed host reads
and retains its refusal and available host rows. No reader yields Whole; recovered syntax suppresses witnesses.
Run the per-file filter and owner-preparation gates in upgrades §§1.4 and 4.4. Keep the 7.3% Tastemaker join gain.

## 11. Not checked

- Quotes: every `@rev:path:line` quote in this sheet passes check-quotes.py. Prose references written `path:line`
  without `@` (for example `CS/frontier.rs:93`, `tastemaker.toml:105`, `review-performance.md:24`) were checked by hand
  one at a time, except the evidence-repository script names in section 8, which were found by `grep -l` only.
- The bodies of `pair_summary/exact.rs` (1,061 lines) and `pair_checks.rs` lines 400-1160 (the witness evaluator) were
  not read line by line; they move unchanged. `Builder::step` was read arm by arm
  (`@2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1335` to :1622): every arm reads only the step itself (its
  arguments, and `conjuncts`, which `conjuncts(step)` derives from the step, :1681), its inputs' summaries, and for two
  arms the input steps (`Antijoin`'s `rejected_filter(j, steps, ..)` :1440, `Axis`'s `steps[a.relation.0]` a native
  child base :1497); the language-aware parts (`native`, `CHILD`, `regex`, `symbol`, `syntax_symbols`) are the
  screen's. Typed Union combines either branch's variables, common column origins and common parent edges. Antijoin
  incorporates rejected_filter. Operators retains gate and lineage algebra; witnesses stay in screen.
- A rule's `StepNumber` is not its merged node: build 139 maps each program step to the worker's merged plan through
  `Bound.slots` (`check_session/shared.rs:43-52`), an equal step of two rules sharing one slot; the screen reads that
  map as `BoundPrograms::node(binding, step)` (L47, L72; decision 12). `domain_steps` reads plan's `Crossing.bound`
  (`KeyedBy.nodes` or `Reachable`, their `NodeDemand::Column` steps, as build 139's `Nodes::steps`); whether plan
  prefers `KeyedBy` where build 139 reads `Partition.domains` before `reach` (`CS/pairs.rs:406-416`) is plan's.
- S1 is open. Cost claims for the real screen reader and every listing line naming a table type remain unproven until
  the repaired S1 comparison passes.
- Clear prepared root masks and need answers and scan all row guards before selected witness work.
- Bind each distinct ordered glob list once with Compare::bind_globs. After the literal gate, call holds once.
- Use 4096 tagged slots per worker; match scope, predicate and TextId. Recompute on collision; bypass unsupported
  scopes.
- The perf rows are quoted from `perf-gains.tsv`; no measurement was taken here.
- `FunctionsItem` for the operators sheet is a name from the plan's first draft, not checked against that listing.
- Expand admitted ordinals through bound.bindings, retaining one binding key per hosted layout.
- `reader_run/packet.rs` (689 lines, 4 tests) is execute's (the file's fact packet). The screen uses only `has_rows`,
  `any_symbol` and `columns`, once each in its build 139 files (`check_session/pairs.rs`, `pair_summary*`,
  `pair_checks*`, `pair_skip.rs`); `Packet`'s other public calls (`fill_numbered`, `fill_into`, `table`,
  `operator_columns`, `view`, `partial`, `@2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:153-421`) are
  execute's per-file fill.
- `PresenceMask` on main: no macro hides a reader (no file naming `presence` at f4ae3bd802 has a `macro_rules`, and
  `crates/ryo` uses no `paste!`); its only reader is the test `conformance_emptied/test.rs:89-121` (each operator's
  presence rests on its kernel), carried in domain/operators/tests.tsv:223.
  `execution_domain/src/domain/operator/contract/`
  is 1,677 lines with tests, 199 of them in tests.
- The "+30% switched off" figure was produced on the never-merged probe branch `claude/s2-simplify-probe` (e9dcfa059;
  its commits 4759a077ba and 76467a9996 add the env switches `RYO_PROBE_NO_SCREEN` and `RYO_PROBE_NO_WITNESSES`), 7
  interleaved pairs, arm "no witnesses at all": fastapi +29.9%, dagster +30.3%, the Tastemaker check +14.3%
  (`build/codex/typescript/INBOX.md:5766-5777` in the evidence repository). Build 139 has no such switch
  (`git grep RYO_PROBE 2a207464c`: none).
- No `tm check` was run on a skeleton.
- The tree reads: in the screen's build 139 files (its moves.tsv sources) every tree call is a `node_table::` free
  function: `ids_of_kind` 8, `parent_of` 5, `element_count` 4, `children_of` 4, `ids_of_field` 3, `decoded_of` 2,
  `kinds_present`, `embedded_segments`, and `starts`/`ends` in `@2a207464c:crates/ryo/crates/executor/src/first.rs`;
  `builder`, `enter_node`, `leave_node`, `finished` are in the test `projection_keeps_codes_outside_the_dense_prefix`.
  All are on `TreeRead` or `TreeText`.

## Other crates

- The call owner prepares one immutable Screens per compatible load and target before spread, then freezes the
  dictionary.
- PrepareScreensEnv supplies Price, Compare, Catalog, Description and Instruments through new in that order.

## Profiling

Takes the kit: `PrepareScreensUseCaseImpl::new`, `ScreenUseCaseImpl::new`, `PriceService::new`, `ClausesService::new`,
`WitnessRunService::new`. Points: one `ScreenPoint` enum on the listing (private) with `From<ScreenPoint> for
PointName`:

- `screen.prepare_screens` (`PrepareScreens`)
- `screen.prepare.live` (`PrepareLive`)
- `screen.prepare.proof` (`PrepareProof`)
- `screen.prepare.rows_and_skips` (`PrepareRowsAndSkips`)
- `screen.prepare.roots` (`PrepareRoots`)
- `screen.prepare.arrange` (`PrepareArrange`)
- `screen.prepare.bind_clauses` (`PrepareBindClauses`)
- `screen.prepare.bind_atoms` (`PrepareBindAtoms`)
- `screen.screen.contents` (`ScreenContents`)
- `screen.contents.populate` (`ContentsPopulate`)
- `screen.screen.checks` (`ScreenChecks`)
- `screen.checks.row_guards` (`ChecksRowGuards`)
- `screen.checks.witness` (`ChecksWitness`)
- `screen.checks.exact` (`ChecksExact`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- engine-relation skip (`Description::class_of`): none: per-element
- step compiler (`Builder::step`, domains, needs): none: per-element
- one witness test (`File::pass`, `pass_miss`): none: per-element
- node-set evaluation (`nodes_miss`, six domain families): none: per-element
- regex and glob tests (`Matcher::is_match`): none: per-token
- distinct-word scan (`FileSymbols::any`): none: per-token
- per-family test counters (`Meter`, `Sample`, PAY lines): none: per-element

Swappable parts injected through `new`: prepare phase "arrange": `Price::arrange`, the cost order (`Price`; the paths
pass after it is optimize's, inside `screen.prepare_screens`, decision 13); contents
pass, `FileSummary::excludes` (`Clauses`); checks pass, `Checks::exclude` (`WitnessRun`).

Landing-gate lines (per-file points):

- `screen.screen.contents`, `screen.contents.populate` (per file): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.
- `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` (per file): +0.2%
  instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
- The two injected per-file seams (`Clauses::contents`, `WitnessRun::checks`, generic, never `dyn`): +0.2% instructions
  or less against build 139 on fastapi and dagster, with InstrumentsOff.

Kit and private services: the twelve crate-private unit services (`ScreeningService`, `SummarizeService`,
`AtomsService`, `FiltersService`, `SelectionsService`, `CompileService`, `OptimizeService`,
`ProjectionsService`, `PredicatesService`, `GuardsService`, `CertifyService`, `EvaluateService`) take no kit (PATTERN.md
section 9 rule 1: a service "hands a clone to nothing it builds"); each point is entered by the holder that calls
them: the `screen.prepare.*` points but `arrange` by `PrepareScreensUseCaseImpl`, `screen.prepare.arrange` by
`PriceService`, `screen.screen.contents` and `screen.contents.populate` by `ClausesService`, `screen.screen.checks`
and `screen.checks.*` by `WitnessRunService`.
