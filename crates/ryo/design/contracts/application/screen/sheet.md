# application/screen
STATUS: drafted (28 Nov 2026; reviewed in review.md, not agreed). Bead ryo-fmx3.1.13.23.4.10.
Revised after review.md (28 Nov): the placeholder rule key became operators' `RuleOrdinal`, the file's words symbols' `TextId` (with the symbols sheet's renamed dictionary types), and the aim-3 list and the same-layer import decision (B10) were added.
Adversarial review (28 Nov): the file port could not lend store readers while filling on first use, could not see
partial reads without filling, and the screen could not bind its own words through a frozen dictionary, so the port now
copies out per column (`column_into` [NOCOPY 28 Nov: now `facts`, a lent reader; section 5n], `any_word`, `read_in_part`), `screen` threads the worker's `Dictionary`, and
`prepare` freezes its words into `Screens::symbols()`; `located` takes `&Screens`; `words()` is per position;
decision 1 follows the operators listing. Findings and the needs on other sheets: `adversarial-review.md`. Lines it
changed are marked [ADV].
Re-review (29 Nov, bead ryo-fmx3.1.13.23.4.149; review.md beside this sheet): `screen` takes a `ScreenPass` so M15's two calls are told apart; `prepare_screens` is called per worker (M14) with the worker's `BoundPrograms` and dictionary, into which it interns the clause words (decision 7, open); `Screens::symbols` and `ScreenLanguage.number` leave the crate; the work order and tests follow; section 5r.
System review (28 Nov): every item it needed from other sheets is now listed (operators `PreparedProgram::call`/`inputs`, so row 35 has its carrier; plan's step = node numbering; the four tree reads on `TreeRead`; execute's `ScreenFile` not generic), so `prepare` has typed steps; this listing is unchanged.

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c, B133 = f0219b3b3. Every quote is one line, two spaces,
`@rev:path:line`; all were re-checked with `git show "REV:PATH" | sed -n 'Np'` (section 11 gives the count).
"X" below is `crates/ryo/crates/executor/src` at TIP; "CS" is `X/check_session`.
Lines of `api.txt` that name a table type (`Position`, `NameText`, `CellWord`, `ColumnNumber`; `TreeRead` is
`domain/tree`'s since 28 Nov) are UNPROVEN until `domain/table/spike.md` records a pass. [ADV] The spike FAILED (variant B +0.49% on dagster against
+0.2%); since the port no longer names `Tables`, no line of this listing depends on the lent reader the spike measured.

FLAGS 29 Nov: F2: `ScreenUseCase::screen(.., ScreenPass, ..)` is two methods, `contents` (before execute's fill) and `checks` (after it); `ScreenPass` goes (api.txt). Text below that names `ScreenPass` is the record. [changed: FLAGS 29 Nov: F2]

## 1. Owns
Which of a file's programs can produce a row in that file, decided before they run.
(One thing. "Can produce" has four answers: no, maybe, only from these carried inputs, and "exactly these nodes"
when the screen can prove the rows itself; the last is decision 2. Running a program, writing its rows, the
cross-file phase and rule applicability are other crates'.)

## 2. On main (f4ae3bd802)
**There is no unit of this name on main, and no screen in the tip's sense** (no per-file test of a rule's necessary
witnesses before evaluation). Three precursors exist, in three crates:
- **A per-operator presence contract, declared and read by nobody.** `execution_domain` states for each operator
  which inputs must have a row in a file for it to answer any row there:
  ```
  pub enum PresenceMask {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/presence/types.rs:12
      pub presence: PresenceMask,  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/types.rs:100
  fn presence(kind: OperationKind) -> PresenceMask {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/service.rs:219
          Union => PresenceMask::AnyOf(InputMask(3)),  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/operator/contract/service.rs:227
  ```
  3 public items (`PresenceMask`, `InputMask`, `RowFailure`, in `presence/types.rs`, 50 lines). `git grep
  "\bpresence\b"` over `crates/ryo/crates/*.rs` finds the field written at `service.rs:213` and read nowhere: the
  destructuring at `service.rs:334-339` takes `contract`, `effects`, `absence` and drops the rest with `..`. Proof:
  doctests that name the types only; no behaviour test.
- **Emptiness at run time, per plan node** (the ancestor of perf row 38, which is execute's):
  ```
  pub(crate) enum NodeMove {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:264
      Empty(PlanNodeId),  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/types.rs:270
  ```
- **Rule applicability per file** (accepted syntax, and whether a rule governs the path):
  ```
      pub(in crate::application::file_analysis) fn gate_rules(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/gating/service.rs:90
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
```
pub trait ScanUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:24
pub(crate) enum NeedVerdict {  @f0219b3b3:crates/ryo/crates/engine/src/domain/needs/types.rs:9
pub(crate) struct NodePresence {  @f0219b3b3:crates/ryo/crates/engine/src/domain/scratch/types.rs:330
```
No public screen item there either: it was private to the scan.

## 3. On the perf branch (2a207464c)
**Where.** 19 files of the proof-of-concept crate, **6,882 lines without tests** (counted per file up to its
`#[cfg(test)]`): `X/pair_summary.rs` (1,892) and its nine sub-modules `X/pair_summary/{compact, cost, exact, groups,
paths, patterns, precheck, project, regexes}.rs` (2,276); `X/pair_checks.rs` (1,330 of 1,378) with `counts.rs` (49)
and `witness.rs` (83); `X/pair_skip.rs` (527 of 610); `CS/pairs.rs` (483) and `CS/pairs/atoms.rs` (121);
`X/first.rs` (50); `X/reader_run.rs` (42) and `X/reader_run/pairs.rs` (29). Every module is public from the crate
(`pub mod pair_summary;`  `@2a207464c:crates/ryo/crates/executor/src/lib.rs:18`, likewise `first`, `pair_checks`,
`pair_skip`, `reader_run`, `check_session`).

**Public items: 271** by `^pub (struct|enum|fn|trait|type|const)` and `^    pub (const )?fn ` over those 19 files
(pair_summary.rs 62, pair_checks.rs 55, pair_skip.rs 32, pair_summary/exact.rs 22, cost.rs 21, regexes.rs 12,
CS/pairs.rs 11, atoms.rs 10, patterns.rs 9, compact.rs 8, first.rs 7, precheck.rs 5, project.rs 5, witness.rs 4,
counts.rs 2, paths.rs 2, reader_run.rs 2, groups.rs 1, reader_run/pairs.rs 1). Public fields are not counted.

**Two screens, one after the other, per file.**
1. *The content screen* (`pair_skip`): from each program's plan, clauses of kinds, fields and identifier words that
   must occur in the file; tested against the kinds present in the tree, its fields and its distinct words, before
   any fact is filled. It retires a program outright only when the program reads no provider fact:
   ```
   pub type Clause = Rc<BTreeSet<String>>;  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:7
   pub struct BoundSummary {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:308
       pub fn bind(  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:316
   pub struct FileSummary {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:423
       pub fn excludes(  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:446
   pub fn file_requirements(  @2a207464c:crates/ryo/crates/executor/src/reader_run.rs:12
   ```
2. *The witness screen* (`pair_summary`, `pair_checks`, `CS/pairs`): an abstract run of every program's plan steps
   over witness domains (`Domain`, 28 variants) and needs (`Need`, 12 variants), compiled once into one program per
   set of programs, then evaluated per file over the tree and the facts it asks for; for some outputs it proves the
   exact nodes (a "certificate") and the rule is answered without evaluation:
   ```
   pub enum Domain {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:41
   pub enum Need {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:72
   pub struct Program {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:109
       pub scratch: std::cell::RefCell<super::pair_checks::Scratch>,  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:110
   pub struct Builder<'a> {  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:240
       pub fn step<'a>(  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1335
   pub fn prepare_plans(  @2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1701
   pub struct Certificate {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/exact.rs:38
   pub enum LocationColumn {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/exact.rs:46
       pub fn selected_columns(  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1183
   pub struct Checks {  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:13
       pub fn from_roots<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:35
       pub fn exclude(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:168
       pub fn asked_first(&self) -> Vec<l::Relation> {  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:353
       pub fn exact_locations(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:371
   pub struct Retained {  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:427
       pub fn merged<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:437
   ```
   The order of a screen's tests is a fixed price per test family, applied when the program is compiled:
   ```
       pub fn price(self) -> u8 {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/cost.rs:39
   pub fn arrange(p: &mut Program, omit: u16) {  @2a207464c:crates/ryo/crates/executor/src/pair_summary/cost.rs:207
   ```

**What the language tells it** (from the driver's language handle, turned into the screen's own two types):
```
pub struct Vocab {  @2a207464c:crates/ryo/crates/executor/src/first.rs:7
pub struct Language {  @2a207464c:crates/ryo/crates/executor/src/first.rs:22
pub fn reader_declaration<L: FileSource>(parser: Option<&L>) -> first::Language {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:72
pub struct SourceWords {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:19
```
Two relation names are compared as text inside the screen:
`pub const SYNTAX: [&str; 2] = ["semantic-syntax", "syntax-tree"];`  `@2a207464c:crates/ryo/crates/executor/src/first.rs:4`
(and `CHILD` at `:5`); they are catalog names, not a language's.

**Who calls it.** Only the driver `visit`, in `X/check_session.rs`, at lines 907 (`merged`), 962
(`file_requirements`), 966 (`BoundSummary::bind`), 1175 (`FileSummary::excludes`), 1211 (`asked_first`), 1286
(`Checks::exclude`), 1290 (`exact_roots`), 1302 and 1305 (`exact_locations` into `publish_locations`):
```
    let (scope, screen, positions) = state.screens.merged(parser, programs, program_of, &needed, cut_of);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:907
                        reader_run::file_requirements(&program.typed, &language)  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:962
                    let requirements = Rc::new(BoundRequirements::bind(&clauses, &mut prerequisite_clauses, |word| run.sym(word)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:966
                    && contents.excludes(b.test, &b.requirements, |out| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175
                if excluded && b.facts.is_empty() && b.named.is_empty() && !unknown_permission {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1187
                let asked = screen.asked_first();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1211
                        if let Some(locations) = screen.exact_locations(positions[binding]) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1302
                                |(emit, ((rule, _, subject, keys), (columns, mask)))| finish::session::publish_locations(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1305
```
Outside the screening files, three more files name it: `X/finish/session.rs` and `X/finish/answer.rs` (the location
columns, to write a certified answer) and `X/lib.rs`:
```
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
```
                let (home, absent) = b.absent.get_or_insert_with(|| (id.0, Vec::new()));  @2a207464c:crates/ryo/crates/executor/src/check_session/pairs.rs:336
```
and read by the cross-file phase (`CS/frontier.rs:93`).

**How often.** Prepared once per worker shard and per set of admitted programs (`Retained::merged`, kept in
`ReaderState`; `dispatch` gives every shard a fresh `ReaderState`, so ten workers prepare it ten times); a program's
file requirements once per program and reader, kept on the program behind a `Mutex`:
```
    pub requirements: std::sync::Mutex<Vec<(Option<usize>, std::sync::Arc<Requirements>)>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:65
```
Per file: one content screen per (program, file) pair, memoised per bound clause; one witness screen run per file
over all its pairs.

**Proof on the tip.** 7 `#[test]`, all unit tests inside the files:
```
    fn a_missing_shape_leaves_word_projection_unasked() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:533
    fn incomplete_alternatives_cannot_prove_absence() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:556
    fn programs_share_a_clause_and_reset_its_answer_for_a_new_version() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:580
    fn projection_keeps_codes_outside_the_dense_prefix() {  @2a207464c:crates/ryo/crates/executor/src/pair_skip.rs:597
    fn a_partial_read_leaves_no_word_or_row_in_the_next_file() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1336
    fn absent_symbol_matches_the_empty_literal_and_keeps_its_identity() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1348
    fn reserved_reason_has_a_spelling_but_does_not_equal_a_literal_with_that_spelling() {  @2a207464c:crates/ryo/crates/executor/src/pair_checks.rs:1361
```
No test in `pair_summary` (4,168 lines with its sub-modules), `CS/pairs.rs`, `atoms.rs` or `first.rs`. No acceptance
scenario. The real proof is indirect: the linter parity suites (the same findings with the screen as without), run
through the lint images.

**Tastemaker.** No entry names screening. The executor crate's entries cover it: `crate-executor`
(`crates/ryo/tastemaker.toml:105`) and the two allowlists at `:31` and `:32`.

## 4. What changed between them
- **Added on the tip: the whole concept** (6,882 lines, 271 public items). It came in with the vector engine,
  which lived in `crates/engine/benches/vec` (first commits on these paths: `21fb355070`, `a03d81f133`, 23 Nov,
  "Separate the vector planner and executor from the Python host") and was moved to `crates/ryo/crates/executor/src`
  by `f2869d1f74` (26 Nov, "renames only"). `git log` on the screening paths, both homes: **120 commits** from 23 to
  27 Nov. The ones that shaped the interface:
  - `aeef47577d` (24 Nov) "Bind shared literal globs and certified pair decisions on the typed plan" and
    `cabb17e1ad` "Use one pair evaluator for bound roots and certify their exact locations": the certificate path.
  - `dca7507469` (24 Nov) "Reuse file prerequisite clauses across programs and read the existing kind bitmap".
  - `909735c97a` (25 Nov) "Remove the empty-answer verifier from pair screening" (perf row 11).
  - `d6de8581df` (25 Nov) "Prepare one merged file screen per admitted program set and visit its roots once".
  - `3be7fb5185` (25 Nov) "Use the numbered field lists and share one distinct-word scan between both screens".
  - `4b6cf1c93b` (25 Nov) "Fill a relation the first time a witness or a step loads it for the file" (row 12), after
    `1cfebbdfe3` "Fill a file's relations in two steps: the screen's before it runs, the rest for the survivors" was
    tried and reverted (`d0b8ea76b6`).
  - `9b9ccf7e3b` (25 Nov) "Screen the project-layout and executable-permission witnesses on the file's own rows":
    the reach into `Layout` and `host_columns`.
  - `b5804c7789` (27 Nov) removed unread counters and debug audits from these files.
- **Removed:** main's per-operator presence contract went with `c46607e439` (27 Nov, "the old operator contract
  ... go"); `NodeMove` with `861c7de10e` (26 Nov, "the old executor goes"); `gate_rules` with `ff4533b99a` (26 Nov,
  "the old engine arms are deleted"). The tip does the applicability gate in the driver
  (`X/check_session.rs:1161-1171`) and per-step emptiness in `X/finish/{emptyprop, known}.rs`.
- **Changed:** nothing carried over; the tip's screen is new code beside the deleted precursors, not a change of them.
- **Lost that should not have been:** `PresenceMask` / `InputMask` / `RowFailure`: a designed per-operator contract
  ("Which inputs must have a row in a file for an operation to answer any row there") deleted because nothing read
  it, while the tip re-derived the same knowledge a third time in `Builder::step` (`pair_summary.rs:1335-1622`).
  [ADV] Its home is operators' drafted `Gate` (`AllOf`/`AnyOf`/`Never`, `PreparedProgram::gate`), read by this crate at
  `prepare` (decision 1).

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)
`api.txt` beside this sheet: **34 public items** (2 traits, 12 trait methods, 1 associated type, 7 structs,
6 enums, 6 inherent functions) plus 17 variant lines and 3 impl lines [OWNER 28 Nov no Option: was 30, 9 and 3;
ADV: was 29, 10 and 3]. Main: 0 items of the
concept (3 precursor items in `execution_domain`, none read). Tip: 271.

**[OWNER 28 Nov] No `Option` in the interface.** Owner: "optional is moronic". Each of the four, read at TIP:
- `ScreenLanguage.number: Option<LanguageNumber>` and `words: Option<SourceWords>` were `None` together, for files no
  language claims (the tip's `parser: None`: no kinds, no fields, no source words, nothing numbered or expanded,
  every file relation available; `check_session/pairs.rs:28-31`, `:78-97`). Now two calls: `prepare` for a language,
  with both fields required, and `prepare_unclaimed(&Programs)`; execute already keeps the second as
  `ScanInputs.unclaimed`. Every linked language returns `Some` source words (the python, rust and typescript walk
  contracts), so a language's `words` is required.
- `words() -> Option<&[TextId]>` was the tip's `provider.projects_words.then_some(provider.text.as_slice())`
  (`check_session.rs:1286`): words are projected for a file only when one of its rules asks. Now
  `PositionWords { Projected(&[TextId]), NotProjected }`.
- `rows_known -> Option<bool>` was `packet.has_rows` (`packet.rs:296`): unknown when not requested, not yet filled or
  read in part. Now `RowsKnown { Rows, NoRows, Unknown }`.
- `any_word -> Option<bool>` was `packet.any_symbol`: unknown when not filled, read in part or not a Symbol column.
  Now `WordScan { Matched, NoneMatched, Unknown }`.
Programs' `reads` and `input` took `Option<LanguageNumber>`; applied 28 Nov (reconcile): `prepare` reads
`Programs::reads(rule, language.number)`, `prepare_unclaimed` reads `Programs::reads_unclaimed(rule)` (programs'
second call; `FileLanguage` stays execute's).

**[ADV] Corrections from the adversarial review** (`adversarial-review.md`, A1-A6):
- `facts(&self, Relation) -> Facts<S::Reader<'_>>` could not be implemented: filling on first use writes the store
  (`Tables::write(&mut self)`) and interns words while earlier readers borrow the store (`Tables::read(&'t self)`)
  and `symbols()` lends the dictionary (the spike's F3). The tip lends no reader: its `read` closure copies a relation's
  columns into the screen's buffer (`CS/pairs.rs:294`) and threads `&mut FileWords`. Now: `column_into` (one column into
  the screen's `Vec`, fills on first call), `any_word` (the tip's zero-copy, early-exit `packet.any_symbol`,
  `CS/pairs.rs:246`), and the worker's `&mut Dictionary` as an argument of `screen`; `S`, `Symbols` and `symbols()` go.
- Partial reads: a rule reading any relation read in part is never excluded (`CS/pairs.rs:323`), including relations
  the screen never loads, and `Answered` needs none in the file (`X/check_session.rs:1301`). Now `read_in_part()`, one
  call per file, never fills; and `ScreenLanguage.number` so `prepare` reads `Programs::reads` (`filled`, `declared`).
- Words: `BoundSummary::bind(.., |word| run.sym(word))` (`X/check_session.rs:966`) interns words no plan literal holds
  (last segments, `X/pair_skip.rs:156`; kind and field names; the empty word), which `FrozenDictionary::find` cannot give.
  Now `prepare` layers `Programs::symbols()`, interns them, freezes into `Screens::symbols()`, and every worker of the
  language layers from that.
- `located` needs the prepared certificate columns (`CS/pairs.rs:386`): it takes `&Screens`.
- `words()` is one word per tree position (`X/pair_checks.rs:147`, `:583`), not the distinct words.

**Corrections to the claim it starts from** (plan Appendix A 3.8, `PLAN.md:1261-1275`):
- `screen(&self, screens, file: FileFacts<'_>, ...)` cannot work: the tip's screen needs more than `FileFacts`
  (`pub struct FileFacts<'f> {`  `@2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:35`), namely
  which reads were partial, the host's own rows (executable permission), a project layout's rows, the completeness
  of the numbered projections, a "has rows" probe that does not fill, and the file's distinct words as run symbols.
  The draft replaces `FileFacts` with a port the caller implements, `ScreenFile`, crossed per relation, not per
  cell. `FileFacts` also carries `&mut dyn FactSource`, a `dyn` the owner's rule excludes from the hot path.
- `Verdict { Skip, Run, Answered(Located) }` lacks the cross-file case: for a program whose output crosses files the
  tip records which carried inputs this file cannot contribute (`CS/pairs.rs:335-346`). Added: `Verdict::Absent`.
- `Answered(Located)` as a payload allocates per pair; the tip borrows the mask from the screen's state. The draft
  keeps the variant bare and reads the nodes from `ScreenScratch::located`.
- `prepare(&self, programs, vocabulary: &Vocabulary)`: the tip needs the language's kinds, fields, source words and
  relation availability, and the run's symbols (to bind clause words once). Drafted as
  `prepare(&Programs, &ScreenLanguage<'_>)` [ADV: the dictionary argument went; `prepare` layers `Programs::symbols()`].
- Added `Screens::asked_first`: the relations to fill in one provider call before the screen runs (perf row 24,
  one provider call per file), computed once at prepare instead of per file.

**Revised after review.md (section B, "RuleOrdinal"; B2).** The first draft named a program by a placeholder,
`ryo_programs::SelectedRuleOrdinal`, which no sheet defines. `screen`, `ScreenScratch::absent` and
`ScreenScratch::located` now take operators' `RuleOrdinal` (`pub struct ryo_operators::RuleOrdinal(pub u32)`,
operators api.txt:68), the key programs (`Programs::cut`, `Programs::emit`), execute (`EnabledRule.rule`) and project
already use, so a verdict is keyed as the answer it decides. `ScreenFile::words` gives the file's distinct words as
the run's numbers, which review B2 names `ryo_symbols::TextId` (the per-file `Symbol` stays in relations). The symbols
listing's revision also renamed its dictionary types (symbols decision 1): `FrozenSymbols` -> `FrozenDictionary`,
`SymbolsUseCase` -> `Lookup`, `SymbolLayer` -> `Dictionary`; this listing follows.

**The calls.**
```
pub trait ScreenUseCase: Send + Sync {                                                                     @new
    fn prepare(&self, programs: &Programs, language: &ScreenLanguage<'_>) -> Screens;                  // [ADV]
    fn prepare_unclaimed(&self, programs: &Programs) -> Screens;                                       // [OWNER]
    fn screen<F: ScreenFile>(&self, screens: &Screens, programs: &[RuleOrdinal], file: &F,         // [ADV]
                                 words: &mut Dictionary, scratch: &mut ScreenScratch, verdicts: &mut [Verdict]);
}
```
- `prepare` is, in one call and once per language when rules load: `vocabulary` + `reader_declaration` (the
  language's words), `Checks::from_roots` -> `prepare_plans` (the witness program over every program's plan steps,
  shared by step identity), `cost::arrange` (test order by fixed price), `file_requirements` +
  `BoundSummary::bind` (the content clauses) and `Atoms::bind`. [ADV] Words are bound once, into a layer of
  `Programs::symbols()` that `prepare` freezes and keeps as `Screens::symbols()`, instead of `run.sym` per worker; each
  rule's reads come from `Programs::reads(rule, language.number)` (in `prepare_unclaimed`, `Programs::reads_unclaimed(rule)`). It reads each program's emit and cut from
  `Programs` and the steps from `Programs::plan()`: `PreparedProgram::{gate, summary}` for the operator's part and, a need
  on the operators sheet [ADV], each node's call and inputs (`Builder::step` takes the typed step and its inputs'
  summaries, `pair_summary.rs:1335-1341`). Infallible, as `prepare_plans` is today. [OWNER] `prepare_unclaimed` is the
  same for files no language claims: no kinds, fields or source words, every file relation available, each rule's
  reads taken for no language.
- [changed: REVIEW 29 Nov: I1, J3 (M15): two calls per file, told apart by `ScreenPass`: `Contents` (`FileSummary::excludes`, before execute's fill) and `Checks` (`Checks::exclude`, then `exact_roots`/`exact_locations`, after it); section 5r] `screen` is, per file: `FileSummary::excludes` for every pair, then `Checks::exclude`, then `exact_roots` /
  `exact_locations`. `programs` names the file's pairs (the tip's `active`, `(binding, slot, excluded)`), and
  `verdicts[i]` answers `programs[i]`. The caller allocates `verdicts` once per worker. [ADV] `words` is the worker's
  `Dictionary`, a layer of `screens.symbols()`; the file's words and fact cells are numbered in it, and a fill on
  first use interns into it, so it is threaded as `&mut` as the tip threads `&mut FileWords` (`CS/pairs.rs:294`).

**What must be handed in: the file, per file.**
```
pub trait ScreenFile {                                                          // [ADV] no `S`   @new
    type Tree: TreeRead;
    fn tree(&self) -> &Self::Tree;                               // was `tree: &l::NodeTable`
    fn source(&self) -> ByteSlice<'_>;                           // [ADV] was `bytes: &[u8]` (SourceContains)
    fn path(&self) -> SourcePath<'_>;                            // [ADV] was `path: &str` (globs, captured paths)
    fn words(&self) -> PositionWords<'_>;                        // [OWNER] was `Option<&[TextId]>`; [ADV] per position
    fn complete(&self) -> Completeness;                          // was the `Demand` at check_session.rs:1179-1183
    fn read_in_part(&self) -> &[Relation];                       // [ADV] was `said` / `partials`, recovery, permission
    fn rows_known(&self, relation: Relation) -> RowsKnown;       // [OWNER] was `Option<bool>`, `packet.has_rows`
    type Reader<'r>: TableRead + Copy where Self: 'r;            // [NOCOPY 28 Nov] the filled relation, lent in place
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>>; // [NOCOPY 28 Nov] was `column_into(.., &mut Vec<CellWord>)`;
                                                                 // [ADV] was the `read` closure (`packet.columns`)
    fn any_word(&self, relation: Relation, column: ColumnNumber,
                test: impl FnMut(TextId) -> bool) -> WordScan; // [OWNER] was `Option<bool>`; [ADV] `packet.any_symbol`
}
```
Execute implements it. [NOCOPY 28 Nov: `facts` fills a relation the first time the screen asks (row 12) and lends it as a `Copy`
reader; no column is copied out of the store (section 5n). The ADV text that follows is what `column_into` did.] `column_into` fills a relation the first time the screen asks (row 12), copies one column
into the screen's own buffer (the tip copies into `WitnessTables` through `packet.columns`, `CS/pairs.rs:294`), and
answers the host's rows and a project layout's rows itself, so the screen no longer knows `host_columns`, `Layout` or
`supplied_permission`. [ADV] Node cells arrive as this file's `Position` and Symbol cells as `TextId`s of `words` (the
tip's `packet.columns` strips the file number and re-interns, `packet.rs:364`, `:376-386`); a foreign node, a relation
not requested or one answered in part is `Facts::Unknown`, and the screen never excludes on it. `read_in_part` lists
every relation read in part in this file, whatever the cause (the provider, a failed read, unknown permission, the
parse's recovery); a rule reading one is never `Skip`, a file with any is never `Answered`. `rows_known`,
`read_in_part` and `any_word` never fill. `words()` holds one word per tree position, indexed by `Position`
(`SyntaxText::at`, `pair_checks.rs:147`): literal positions and certificates need the position; the distinct scan stays
in `ScreenScratch`. Calls are per file, per relation or per column; nothing hands out a reader, so no reader is built
per cell (the spike's F8) and no borrow of the store outlives a call (F3). The one per-cell step behind the contract is
`any_word`'s closure, inlined in execute's loop as the tip's closure is.

**What comes out.**
```
pub enum Verdict { Skip, Run, Absent, Answered }                                                           @new
```
- `Skip`: no row possible; execute answers the pair empty (today `answers.set_empty` or `excluded = true`). [ADV] For
  a cut rule, every carried input is absent and execute hands each up empty (`CrossFileSink::none`).
- `Run`: evaluate it.
- `Absent`: a cross-file program; `ScreenScratch::absent(rule)` says, per carried input, whether this file has none
  (today `b.absent`, read by `CS/frontier.rs:93`). Every input absent is `Skip`.
- `Answered`: the screen proved the rows; `ScreenScratch::located(&screens, rule)` [ADV: takes `&Screens`, where the
  prepared location columns live, `CS/pairs.rs:386`] gives, per emit, the location columns and the
  node set, which execute writes through today's `publish_locations`. Execute may still treat it as `Run` when the
  binding has a project layout (today's extra condition `!b.layout.is_empty()` at `X/check_session.rs:1301`).
- `LocationColumn { File, Span, Node }` is the tip's type verbatim. `NodeSet<'a>` is new: an opaque borrowed set
  of positions with `iter` and `is_empty`, replacing the tip's `&[u64]` bit mask and `pair_checks::each`, so no
  layout word crosses.

**The types.** `ScreenLanguage<'a> { kinds, fields, words, relations }` and `Offered { numbered, expands,
available, absent }` replace `first::Vocab` and `first::Language`, filled by the caller from the language contract
when rules load (today `Source::{kinds, fields, source_words, numbered_projections, expands, available, absent}`).
`Completeness { kinds, fields, words }` is the tip's `pair_skip::Demand` in the meaning the driver gives it at
`check_session.rs:1179-1183` (which numbered projections the provider certified complete). `Facts` is new [ADV: no
payload; `Rows` (written, zero rows included) or `Unknown`]. [ADV] `ScreenLanguage` also carries `number:
LanguageNumber`, the key of `Programs::reads` [OWNER: was an `Option`; unclaimed files use `prepare_unclaimed`].
[OWNER] `PositionWords { Projected(&[TextId]), NotProjected }`, `RowsKnown { Rows, NoRows, Unknown }` and
`WordScan { Matched, NoneMatched, Unknown }` replace the port's three `Option` returns.

**How it is built.** `Screen`, a unit struct with `Default`, implements `ScreenUseCase`; nothing is handed in at
construction (the operator's part of screening is read from `Programs::plan()` at `prepare`, decision 1 [ADV]).
[changed: REVIEW 29 Nov: J3 (M14): built per worker at execute's `open`, once per language the worker reads; still `Send + Sync` (lint's session keeps it, M19); no frozen words: the clause words are interned into the worker's dictionary (decision 7)] `Screens` is `Send + Sync` and built once per language per request set, with its own frozen words
(`Screens::symbols()`, [ADV]); `ScreenScratch` (`Default`) is one per
worker: it takes everything mutable out of the tip's `Program` (`RefCell<Scratch>`), `WitnessTables`,
`LiteralPositions`, `AtomAnswers`, `FileSymbols`, `SymbolMatches` (the per-symbol pattern answers) and
`FileSummary`.

**What stops being public.** All 271 tip items (listed by module, with examples, in api.txt `# NO LONGER PUBLIC`):
the screen's algebra (`Domain`, `Need`, `CellTest`, `Builder` and its 32 methods), its compiled form
(`pair_summary::Program`, `Certificate`, `Fact`, `Summary`), the per-file machinery (`pair_checks::*`,
`FileSummary`, `Projection`, `Clauses`), the driver-facing types (`Checks`, `Retained`, `Atoms`) and `first::*`.
On main, the three `presence` items leave `execution_domain` for `domain/operators` (decision 1), not for this crate.

| Side | Public items in the concept | After the draft |
|---|---|---|
| main `f4ae3bd802` | 0 (3 precursors in `execution_domain`, unread) | precursors to operators |
| tip `2a207464c` | 271 (19 files, 6,882 lines without tests) | all private |
| draft | **34** (+17 variants, +3 impls) [OWNER: was 30, +9, +3; ADV: was 29, +10, +3] | |

### 5s. System review (SYS 28 Nov)
- Item 1 met: `PreparedProgram::call(PlanNodeId) -> &OperatorCall` and `inputs(PlanNodeId) -> &[PlanNodeId]` (operators);
  row 35 (pairs asked django 175,831 -> 111,944) has its carrier.
- Item 3 met: plan promises step n = `PlanNodeId(n)` and `RelationInput(n)` = `Plan.relations[n]`; a crossing's
  file-local origin steps are named by `Crossing.rows: CrossingRows::{KeyedBy { column, nodes }, Reachable(nodes),
  BelowAncestorDomain(step), All}` (plan listing; OWNER 28 Nov no Option, reconcile: were the optional
  `Crossing.domain`/`ancestor`/`reach`). [changed: RECONCILE 29 Nov (plan's REVIEW 29 Nov item 3): the screen reads
  `Crossing.bound: CrossingBound`, not `Crossing.rows: CrossingRows`, and maps a rule's `Crossing.step` to a node of the worker's
  merged plan through `StepNodes::node` (M9, UNKNOWNS.md U-STEP: a step is not the node "by the same identity")]
- Item 4 met: `kinds_present`, `decoded_of`, `embedded_segments`, `starting_at`/`ending_at` on `TreeRead` (`domain/tree`).  [changed: RECHECK-SHARED 29 Nov: D4: `decoded_of` and `embedded_segments` are on `ryo_tree::TreeText`, `TreeRead`'s supertrait (tree split by concept), so `type Tree: TreeRead` still reaches all four; nothing in the screen changes]
- Item 2 (execute): `ScreenFile` is named without `<S>` in the execute listing; `open` layers the worker's
  dictionary from `Screens::symbols()`.
- Programs' review asked whether `prepare` needs `&FrozenDictionary` beside `&Programs`: it does not take one
  (`prepare(&Programs, &ScreenLanguage)`); the programs' frozen dictionary is read through `Programs::symbols()`.

### 5u. Domain pattern (DOMAIN 28 Nov, bead ryo-fmx3.1.13.23.4.107 phase C)
- **Renames followed** (domain-interfaces.md section 0): `TablePort::{write, read}` -> `Tables::..`, `DictionaryUseCase` -> `Lookup`,
  `InternUseCase::reserve` -> `Intern::reserve`. The listing names none of them in a line body, so only its value tags change.
- **nu-hex 0.4.0** (PM 28 Nov, tm-entries.md 5b): `src/domain/screening/` is a concept. Its interface `Screening` (crate-internal)
  holds the two pair decisions both use cases call: `pairs` (at `prepare`/`prepare_unclaimed`: the certified pair decisions of
  one `ScreenLanguage`, or of the unclaimed files, read from `Programs::plan()`) and `verdict` (at `screen`: one file's
  `Verdict` from its `Occupancy`, `Presence` and the prepared pairs). `ScreeningService` is stateless; both use cases call it
  statically. Values move out of `types/`: `screening/{node_set,screen_scratch,screens}/value.rs`. Five tests: callers = the two
  use cases; crossed once per language (`pairs`) and once per file (`verdict`); fixture = the real service over a three-rule
  `Programs`; second backend = pair decisions precomputed per language set; no `Option` (the OWNER pass), no bare primitive.

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-screen`, `nu-hex-screen`, `idiomatic-rust`; tm-entries.md):
rows V3, V17, V33, V52, V58, V79 of tm-violations.md.

- **Two use cases, one method each** (`use-case-methods`, V33). `prepare` and `prepare_unclaimed` are one use case,
  `PrepareScreensUseCase::prepare_screens(&self, &Programs, ScreenTarget<'_>) -> Screens`, where `ScreenTarget::Claimed(&ScreenLanguage)`
  is the old `prepare` and `ScreenTarget::Unclaimed` the old `prepare_unclaimed` (both built once per language per request set, as
  before). `screen` is `ScreenUseCase::screen`, unchanged in signature and still generic over the file `F: ScreenFile`.
- **Full paths** (`import-directions`, entry `directions-root`, V17): the traits are `ryo_screen::inbound::use_cases::<dir>::interface::*`, the structs
  `ryo_screen::inbound::use_cases::<dir>::use_case::*`; the crate root re-exports types only.
- **Implemented by use-case structs** (`use-case-declares`, V52): the data type `Screen` goes; `PrepareScreensUseCaseImpl` and
  `ScreenUseCaseImpl` hold nothing (no port: the plan, the language data and the file come in the call), built with `new()`. [changed: RECHECK 29 Nov: C1: since PROFILING 29 Nov they hold their injected parts and the kit, `PrepareScreensUseCaseImpl<P: Price, I>` and `ScreenUseCaseImpl<C: Clauses, W: WitnessRun, I>` (form A), built by the edge]
- **`ScreenFile`** (was `ScreenFilePort`, V58): execute implements it per file, so it cannot be a port of this crate (its adapter would
  have to live here); it is a value trait in the screen use case's `types.rs`, named for what it is.
- **No bare bool or tuple** (V3): `any_word`'s test answers `WordMatch { Matches, Misses }`; `NodeSet::occupancy -> Occupancy { Empty, Occupied }`
  (was `is_empty -> bool`); `ScreenScratch::absent -> &[Presence]`; `located` yields `LocatedNodes { columns, nodes }`; `Completeness`'s three
  fields are `ProjectionCoverage { Complete, Partial }`; `Offered` is `Numbering`, `ryo_relations::Expansions` (the catalog's word for the tip's
  `expands`), `Availability`, `Presence`; `ScreenLanguage.relations: &[RelationOffer]`.
- **Behaviour values** (V79): `NodeSet`, `ScreenScratch`, `Screens` keep their inherent calls in `types/<name>/value.rs`.

**Files (TM 28 Nov).**
- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types (no use case).
- `src/inbound/use_cases.rs`: `pub mod prepare_screens; pub mod screen;`.
- `src/inbound/use_cases/prepare_screens.rs`, `prepare_screens/interface.rs` (`PrepareScreensUseCase`), `prepare_screens/use_case.rs`
  (`PrepareScreensUseCaseImpl`), `prepare_screens/types.rs` (`ScreenTarget`, `ScreenLanguage`, `RelationOffer`, `Offered`, `Numbering`, `Availability`),
  `prepare_screens/use_case_test.rs`.
- `src/inbound/use_cases/screen.rs`, `screen/interface.rs` (`ScreenUseCase`), `screen/use_case.rs` (`ScreenUseCaseImpl`), `screen/types.rs`
  (`ScreenFile`, the value trait execute implements; `Verdict`, [changed: REVIEW 29 Nov: I1: M15's two calls], `Completeness`, [changed: GAPS 29 Nov: gap 8: `ScreenPass` dropped from the Files list (F2)] `ProjectionCoverage`, `Facts`, `PositionWords`, `RowsKnown`, `WordScan`, `WordMatch`),
  `screen/use_case_test.rs`, `screen/fixtures/fake.rs` (a small `ScreenFile` for the tests).
- `src/domain/screening.rs` (mod lines), `screening/interface.rs` (`Screening`) (nu-hex 0.4.0, DOMAIN 28 Nov: concept 0.2.0, PATTERN.md), `screening/service.rs` (+ `service_test.rs`):
  `ScreeningService` and `impl Screening for ScreeningService`, the pair decisions both use cases call [changed: CONSIST 28 Nov: the
  compiler, evaluator and clauses it composes are fourteen crate-private concepts beside it, section 5x]; `screening/types.rs` (`LocationColumn`,
  `LocatedNodes`, `Occupancy`, `Presence`); values `screening/node_set.rs` + `node_set/value.rs` + `node_set/value_test.rs` (`NodeSet`), the same
  for `screen_scratch` (`ScreenScratch`) and `screens` (`Screens`).
- No error type: neither use case can fail (no `errors.rs`).

### 5x. The screening split into concepts (CONSIST 28 Nov, bead ryo-fmx3.1.13.23.4.111 item b)

The first work order sent about 5,000 tip lines (pair_summary, its nine modules, pair_checks and its two, pair_skip) into
one `screening/service.rs`, ten times the 400-line budget of `idiomatic.arch/file-length` (max-lines 400, the shared
rule block). Each part is now a crate-private concept (PATTERN.md: `interface.rs` with one `pub(crate)` trait,
`service.rs` its implementation, `types.rs`, values in their directories), each file within 400 lines; none is public,
so api.txt does not change. [changed: RECHECK 29 Nov: A2, J3: since PROFILING 29 Nov three of them are public ports, injected through the use cases' `new`: `price` (`Price`, `PriceService<I>`), `clauses` (`Clauses`, `ClausesService<I>`), `witness_run` (`WitnessRun`, `WitnessRunService<I>`); the other twelve stay crate-private unit services and take no kit (PATTERN.md section 9 rule 1)] `screening` stays the orchestration both use cases call and composes the rest:
```
src/domain/
├── screening/        Screening: the pair decisions (pairs.rs 393-426, reader_run.rs 12-42, first.rs 48-50); types: ids, inputs
├── summarize/        Summarize: Builder's core (pair_summary.rs 240-529); value summary/ (154-239)
├── atoms/            Atoms: native, base, symbol, literal, matching, regex, number (530-745)
├── filters/          Filters: same_row, filter, file_test, file_guard, in_branch (746-1055)
├── selections/       Selections: select, at_distance, ordered (1056-1334)
├── witness_program/  WitnessProgram: choices .. prepare_roots (1622-1892); the compiler case table
├── optimize/         Optimize + collections/passes/{compact, groups, paths, patterns, precheck, project, regexes}/item.rs
├── price/            Price: arrange, omit (cost.rs 207-323, less `Meter`, `Sample` and the switch-reading `omitted`: dropped, RECHECK 29 Nov N53); types (1-107); value schedule_plan/ (108-206)
├── projections/      Projections: base, fact_projection, group, required_facts (exact.rs 63-314)
├── predicates/       Predicates: predicate, below, above, select, captured_suffix (315-587)
├── guards/           Guards: guards, possible_rows, Exclusion (588-712, 1026-1061)
├── certify/          Certify: prepare (713-1025), composing projections, predicates, guards
├── evaluate/         Evaluate: the file pass (pair_checks.rs 377-618); types (1-171); collections/domains/{tree, logic,
│                     axes, rows, text, fact}/item.rs, the six families of nodes_miss's `Domain` arms (669-1162; counts.rs
│                     with tree, witness.rs with axes)
├── witness_run/      WitnessRun: SharedAtoms, Program::{selected_columns, evaluate} (1163-1330)
└── clauses/          Clauses: Clause, Clauses, Skip, values (pair_skip.rs 1-251); values bound_summary/ (252-372), projection/ (373-422)
```
`nodes_miss` (pair_checks.rs 654-1162, one 509-line function) is split by its `Domain` arms into the six items of
`evaluate/collections/domains/`, each under 120 lines, behind one `DomainsItem` dispatch. moves.tsv carries one row per
part with its line range; tests.tsv sends the content-screen tests to `clauses/service_test.rs`, the witness tests to
`evaluate/service_test.rs`, the compiler case table to `witness_program/service_test.rs`.

### 5j. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes. PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file (C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `[changed: DI 28 Nov: ..]` with its old text.

- Screen never took a store. It took the worker's dictionary layer as an argument (`screen(.., &mut Dictionary, ..)`,
  `ScreenFile::column_into(.., &mut Dictionary, ..)`, the ADV correction that threaded it as the tip threads `&mut FileWords`).
  Under rule 3 that layer is per-worker state in the worker's scratch: execute's per-file view, which implements
  `ScreenFile` over the scratch and already fills on first use behind `&self`, holds it and interns into it. Both
  arguments go; the copy-out per column (`column_into` into the screen's own buffer) stays, so no reader is lent while a
  fill writes (spike F3). [NOCOPY 28 Nov: superseded; the copy-out is gone and the relation is lent (section 5n).]

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 80 before, 66 after (28 USE CASES, 32 PORTS, 6 FACTORIES). 14 lines are listed private, each with its reason. USE CASES: the two use cases and their types; `Screens::asked_first` stays (execute calls it). PORTS: `ScreenFile`, which execute's per-file view implements, with what it names. Private: `NodeSet` (and `iter`, `occupancy`), `Occupancy`, `LocatedNodes`, `LocationColumn`, `ScreenScratch::absent`/`located` and `Screens::symbols`, which no use case reaches. [changed: REVIEW 29 Nov: A4, A5: `Screens::symbols` leaves the crate: execute read it (5s item 2) while it was listed private, and the clause words now go into the worker's dictionary (decision 7); 70 public lines now (31 USE CASES, 33 PORTS, 6 FACTORIES; PORTS was 33 already, the 32 above missed `Reader`), 13 listed private]

### 5n. Hot data stays in the store (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116; PATTERN.md section 8)
[changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M16): the screen reads a copy, as build 139 copies a relation's columns for it (`packet.columns` into `WitnessTables`, check_session/pairs.rs:281-297; reader_run/packet.rs:355-392: node cells stripped of the file number, closed terms interned); execute's per-file view writes that copy into a store table with `TableWrite::column` (cells the copy makes, so they end in the store) and `facts` lends its reader. The in-place read below is a later perf iteration]
Owner, 28 Nov: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will actually
be implemented like that". `ScreenFile::column_into(.., &mut Vec<CellWord>) -> Facts` copied each column of a filled relation into the
screen's own `Vec`. It is now `facts(&self, Relation) -> Facts<Self::Reader<'_>>` with `type Reader<'r>: TableRead + Copy`: the screen
reads the filled relation in place, by cursor (`TableRead::column`, `ColumnRead::at`), as every other caller of a table does.
- Why the copy existed, and why it can go: the ADV review found `facts` unimplementable because a lent reader borrowed the store while
  the next fill wrote it (spike F3). The table contract's A5 removed that: `Tables::read<'t>(&self, &'t Table) -> Reader<'t>` borrows
  the table, not the store, and the table spike C compiled the real store with a reader alive across `write` (spike-c.md, A5 holds).
  Execute's per-file view keeps each filled table in a slot that never moves once filled (one slot per relation, set once), so a reader
  of an earlier relation stays valid while a later fill writes the store.
- What the screen now decodes itself: a Node cell is the file's raw cell (a foreign node still makes the relation `Facts::Unknown`, decided
  at fill); a Symbol cell is a `TextId` of the worker's layer, which layers on `Screens::symbols()`, so no re-intern is needed (inferred). MOOT 29 Nov: mechanisms.md M12, M14 and M16 reverted it: the screen is prepared per worker with its words in the worker's own dictionary, and its columns are copied as build 139 copies them, closed terms interned on the copy (`@2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:355-392`), so no layer over `Screens::symbols()` is read. [changed: MOOT 29 Nov]
- Enforced by: the shape (`Reader<'r>: TableRead + Copy`), the api.txt gate, Tastemaker `no-cell-copies` (tm-entries.md section 6:
  no `Vec<CellWord>` here), and the contract case `a_screened_relation_is_read_in_place` (section 6). UNPROVEN until built: the
  witness evaluator reading in place against the tip's copied `WitnessTables` is not measured; the gate (gate-nocopy.md) decides.

### 5L. Leaks (LEAK 29 Nov, bead ryo-fmx3.1.13.23.4.134; leaks.md)

Owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and `L<n> drop`).
- Which relations the engine reads from the tree itself is the catalog's answer (`Catalog::tree_reading`, domain/relations 5L), never a match on the relation's name: moves.tsv rows 37, 46 and 78 (the callers in pair_skip.rs and pair_summary.rs ask `nodes`/`edges`) carry the rewrite, each row's note giving the lines as the builder writes them.

### 5df. Data flow (DATAFLOW 29 Nov, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner, 29 Nov: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is tagged `[changed: DATAFLOW 29 Nov: ..]`. Build 139's mechanisms are moved, not redesigned.

- **`CALLS` `Description`** (dataflow.md D17; dataflow.py: `Description` unreached since describe was dropped): build 139's pair screen skips
  engine relations by `class_of` (executor check_session/pairs.rs:87, moved to `prepare_screens`); the listing's
  `# DATAFLOW` comment names it, so relations' `Description` has callers again (relations decision 7).

### 5r. Re-review (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.149; REVIEW-CHECKLIST.md; review.md)

Owner, 29 Nov: "for each crate we'll have a bead to review and revise." What the re-review found and changed; each changed
api.txt line carries `[changed: REVIEW 29 Nov: <check>: ..]`.
- **Two passes, told apart (I1, J3; M15).** M15 keeps build 139's two screens with execute's fill between them, but the
  listing had one `screen` call with nothing to say which screen it is. `screen` now takes `ScreenPass`:
  - `Contents`, before the fill: build 139's `contents.excludes` per rule (`check_session.rs:1174-1199`), reading the tree,
    `words`, `complete` and `read_in_part` only. It never calls `facts`, `rows_known` or `any_word`. It writes `Skip` when
    the rule is excluded, reads no fact or named relation, has nothing read in part and is not a cut rule (`:1174`,
    `:1187-1196`), else `Run`, and keeps the exclusion in `ScreenScratch` (the tip's `excluded` in `active`, `:1199`).
  - `Checks`, after the fill: build 139's `screen.exclude` then the exact roots (`:1286-1305`). A rule already `Skip`
    stays `Skip` and is not screened again; it writes `Skip`, `Absent`, `Answered` or `Run`.
  - Execute passes the same `rules`, `scratch` and `verdicts` to both calls of one file. At `Contents`, `read_in_part`
    answers what is known before the fill (a failed read, unknown permission, the parse's recovery); at `Checks` also the
    fill's partial reads (`:1235-1273`).
- **Prepared per worker (J3, F1, F4; M14).** `prepare_screens` is called by execute's `open`, once per language the worker
  reads and once for unclaimed files, as build 139 merges `Retained` per shard. It now takes the worker's `BoundPrograms`
  and dictionary (next item).
  Row 13 is not carried, and the work order lists no improvement of this crate's own. The listing's "once per language per
  request set" tags, section 7's rows 19, 21 and 49, the summary and the tests follow.
- **The screen's words (A4, A5, B3; M8, M12, M14).** Section 5s item 2 had execute's `open` make the worker's dictionary from
  `Screens::symbols()`, but the listing kept that call private, so A4 and A5 failed. The programs re-review (29 Nov) then
  moved the merged plan and each rule's reads to `BoundPrograms`, made per worker by `Bind::bind(&Programs, BindRequest,
  &mut impl Intern)`, which interns its words into the worker's dictionary. It also dropped `LanguageNumber`. A frozen
  `Screens::symbols()` cannot sit before that: the screens need the worker's `BoundPrograms`, which needs the worker's
  dictionary. So `prepare_screens(&Programs, &BoundPrograms, ScreenTarget, &mut impl Intern)` interns the clause words
  into the worker's dictionary, as build 139's `run.sym` does (`check_session.rs:966`), in the same set-up as the binding.
  `Screens::symbols` and `ScreenLanguage.number` leave the crate. The words come in build 139's order: declared, then
  clause, then file (`:883-893`, `:966`). This is decision 7, recommendation (b).
- **The witness copy stays out of the scratch (F2; M16).** moves.tsv row 57 sent build 139's `Table`/`WitnessTables`
  (`cells: FilledColumns`, the copied columns, `pair_checks.rs:172-178`) into `ScreenScratch`. That would put an owned
  cell list in a type outside table and store (`no-cell-copies`). Under M16 the copy is execute's store table, lent through
  `facts`. `ScreenScratch` keeps each relation's `read`/`answered`/`complete` flags and no cells. The tip's
  `Table.index` is cleared and never read (`:190`), so it is dropped. Row 64's `allowed` (`pair_checks.rs:1062`,
  collected from a column) is read by cursor instead.
- **A concept without its service (D3).** `optimize/` had an interface (moves row 99) and items, but no `service.rs`. It now
  has a row: `OptimizeService` runs build 139's passes in build 139's order, at the call sites in `prepare_plans`
  (`pair_summary.rs:1768`, `:1775`), which move with row 40.
- **Tests (I3, F3).** `screens_are_shared_by_workers` asserted the reverted sharing, so it is
  `screens_prepared_per_worker_answer_alike`. `prepare_is_once_per_language` is `prepare_builds_and_screen_builds_nothing`.
  Two tests are new: `the_contents_pass_reads_no_fact_and_its_skips_stand` (M15) and
  `screen_crossings_equal_the_cells_read` (`tests/crossings.rs`, PATTERN.md section 8 layer 4).
- **Work order (I1, I4).**
  - The gate line is two commands now: `landing-gate.sh` step 4, and `price-root-split.py` with `PRICE_BY_CRATE=1`.
  - The test-list command reads tests.tsv by its absolute path and keeps only rows whose destination is in the crate. The
    listing row is checked by `listing-diff.py`, not by the test list.
  - The crate's test run uses `--features fixtures`, the feature the Cargo.toml row now declares. `tests/parity.rs` uses
    the fixture `ScreenFile`.
- **Unchanged and still true:** no `Option`, no bare primitive, the three sections, no store or dictionary argument, no `dyn`,
  nothing hot copied by this crate, no language or rule concept (leaks.py 0).

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| the 4 content-screen tests (`a_missing_shape_leaves_word_projection_unasked`, `incomplete_alternatives_cannot_prove_absence`, `programs_share_a_clause_and_reset_its_answer_for_a_new_version`, `projection_keeps_codes_outside_the_dense_prefix`) | `X/pair_skip.rs:533-597` | **carried** as unit tests inside the crate; the last builds a `NodeTable` and is restated over `TreeWrite` |
| `a_partial_read_leaves_no_word_or_row_in_the_next_file` | `X/pair_checks.rs:1336` | **carried** (witness tables across files) |
| `reserved_reason_has_a_spelling_but_does_not_equal_a_literal_with_that_spelling` | `X/pair_checks.rs:1361` | **carried**, restated over `Intern::reserve` |
| `absent_symbol_matches_the_empty_literal_and_keeps_its_identity` | `X/pair_checks.rs:1348` | the symbols sheet restates its dictionary half; the witness half is **carried** here |
| main's `syntax_applicability_skips_only_gated_rules_and_names_the_reason` | `core/.../service_test/gating/test.rs:260` | not this crate's: applicability stays in execute (decision 5) |
| the screen never changes a finding: for every case of the linter suites, findings with the screen equal findings with every verdict forced to `Run` | none | **MISSING**. Today only the whole-run parity covers it, and there is no switch that turns the screen off (`VEC_PAIR_FULL` only stops omitting test families) |
| a `Verdict::Answered` case table: the certified rows equal the evaluated rows | none | **MISSING** (the certificate has no test on the tip) |
| [NOCOPY 28 Nov] `a_screened_relation_is_read_in_place`: over a fixture `ScreenFile` whose relation has N cells, `screen` makes no allocation that grows with N (a counting global allocator, as execute's 6n) and the fixture's `facts` is called at most once per relation per file | none | **new**, this crate's `tests/allocations.rs` |
| a `ScreenFile` contract test: `Facts::Unknown` never yields `Skip`; [ADV] a rule reading a relation in `read_in_part` is never `Skip` and a file with any is never `Answered`; `rows_known`, `read_in_part` and `any_word` never fill | none | **MISSING**; the tip's partial-read guards are untested |
| [ADV] the screen's words: a clause word that is no plan literal (a last segment, a kind name) and the same word in a file get one `TextId` (`Screens::symbols()` is the workers' base) | none | **MISSING** |
| `Screens: Send + Sync`, built once, read by many workers [changed: REVIEW 29 Nov: I3 (M14): built per worker; the case is two workers each preparing their own `Screens` from one `Programs` and answering alike] | none | **MISSING**: a compile-time assertion plus a two-worker case |
| [changed: REVIEW 29 Nov: I3 (M15)] the two passes: `ScreenPass::Contents` reads no fact and its `Skip`s stand after `ScreenPass::Checks`; the pair answers equal build 139's `FileSummary::excludes` then `Checks::exclude` | none | **new**, `the_contents_pass_reads_no_fact_and_its_skips_stand` |
| [changed: REVIEW 29 Nov: F3 (PATTERN.md section 8 layer 4)] crossings: over a fixture `ScreenFile` lending a counting reader (table's `fixtures` crossings), `owned_cell` is 0 and `fact_cell + fact_at` equals the cells the screen reads | none | **new**, `tests/crossings.rs` |
| the witness compiler (`pair_summary.rs` and its sub-modules, 4,168 lines: `prepare_plans`, `Builder::step`, `exact::prepare`) | none | **MISSING** on both sides: no test at all today |

## 7. Perf gains it carries
Every row of `perf-gains.tsv` whose crate column names `application/screen` (10 rows), and what in the draft keeps it:

| Row | What | Measured (from the tsv) | State | What in the draft keeps it |
|---|---|---|---|---|
| 11 | empty-answer verifier removed from screening | pairs equal to the old binaries; CPU not reported | live | `Verdict` is final: there is no verify call on `ScreenUseCase`, and execute does not re-check a `Skip` after evaluation |
| 19 | pair screen across the whole session | 22.34 -> 17.04 CPU-s; pairs 557,238 -> 199,111 | live | [changed: REVIEW 29 Nov: F1 (M14): `prepare_screens` per worker at execute's `open`, the merged screen of the worker's admitted rules (`d6de8581df`), read by every file of that worker, as build 139's per-shard `Retained::merged`] `prepare` is called once per language per request set and returns `Screens: Send + Sync`; one value read by every worker and every file (stronger than today: the tip prepares per worker shard) |
| 21 | literal glob compiled once, answer reused per interned subject; visible to the screen | 57.226 -> 36.237 CPU-s | live | [changed: REVIEW 29 Nov: F1 (M14): once per worker, as build 139's `run.sym` per worker] [ADV] `prepare` binds clause words and literal patterns to `TextId`s once, into `Screens::symbols()`; `ScreenFile::words` and Symbol cells arrive as `TextId`s; `ScreenScratch` keeps the per-`TextId` pattern answers (today's `SymbolMatches`); `any_word` keeps the tip's early-exit scan of a symbol column with no copy, and with `TextId` cells drops its per-cell `run.ids.get` lookup. The glob is read from the node's call, a need on the operators sheet (adversarial-review A4) |
| 26 | exact keyed probes; frozen emptiness bit; entry tests cached | probes +4.00% dagster | lost | nothing to keep; the screen keeps deciding from what the producer reports at run time: `rows_known` and `facts` |
| 28 | pair decisions for TypeScript and Rust | hono 19,716 -> 4,196 pairs; 1.176 -> 1.021 | live | `ScreenLanguage` is data from the language contract; no language-specific path; `first::SYNTAX`/`CHILD` are catalog names read through `ryo_relations` |
| 29 | first-half tests ordered by cost | Django 9.93 -> 8.91 | live | the order is fixed inside `Screens` at `prepare` (`cost::arrange`, a fixed price per family); `screen` never looks a cost up |
| 35 | step summaries decide pairs | Django 11.60 -> 9.10; preparation 1.0-1.4 -> 0.045-0.05 CPU-s | live | `prepare` reads the steps of the one plan `Programs::plan()` (shared by `PlanNodeId`): `PreparedProgram::{gate, summary}` for the operator's part. [ADV] **At risk until operators lends each node's call and inputs**: `PreparedProgram` lends neither today (operators api.txt:250-255), and `Builder::step` needs both (`pair_summary.rs:1335-1341`) |
| 38 | empty-run propagation | Django 16.28 -> 14.34 | live | **execute's, not this crate's** (`X/finish/emptyprop.rs`, `known.rs`); `Verdict::Run` puts no constraint on it |
| 46 | engine in `crates/engine`: needs, skip terms | Django 36.0 -> 19.9 | lost | B133's scan contract promised "every program whose anchor occurs in the file runs"; that promise is this crate's `screen` |
| 49 | requirement cache per prepared program and reader | requirement programs 5,110 -> 552 | live | [changed: REVIEW 29 Nov: F1 (M14): once per program, language and worker, as build 139's per-shard cache] the content clauses are computed inside `prepare`, once per program and language, and live in `Screens`; no `Mutex` on the program |

Also carried, though the tsv assigns it elsewhere: row 12 (fill on first use) needs `ScreenFile::facts` (NOCOPY 28 Nov: was `column_into`) to
fill on the first ask and `rows_known`, `read_in_part` and `any_word` never to fill [ADV: before the fix, partials
could only be learned by fetching, which fills]; row 24 (one provider call per file) needs `Screens::asked_first`.
[changed: REVIEW 29 Nov: F1, F4 (M8, M14): row 13 is not carried: the screens are prepared per worker as build 139 prepares them, a later perf iteration; gate-outcome.md still names screen in row 13 (review.md, needs other crates)] Gains to make room for: row 13 (parked, many workers sharing frozen state) needs `Screens: Send + Sync` and the
screen's words frozen once in `Screens::symbols()`, so a worker adds only the file's words [ADV: a frozen dictionary
handed in could not hold the words the screen derives].

**History against the draft (aim 3).** Would have landed inside this crate alone: row 11 (`909735c97a`, the verifier
removed: no verify call exists on the trait), row 29 (cost order, fixed inside `prepare`), row 49 (the requirement cache,
inside `Screens`), row 28 (`37a19687e`, pair decisions for TypeScript and Rust: the languages arrive as `ScreenLanguage`
data), row 26 (lost; its probes and frozen bit would have been private changes), and the interface-shaping commits
`dca7507469` (clauses shared across programs), `d6de8581df` (one merged screen per admitted set: what `prepare` builds),
`3be7fb5185` (one distinct-word scan for both screens: both are private here, the words come from `words`) and
`aeef47577d`/`cabb17e1ad` (the certificate path, behind `Verdict::Answered`). Would still cross: row 12 (`4b6cf1c93b`,
fill on first use: execute's per-file cache behind `ScreenFile::facts` [NOCOPY 28 Nov; ADV: `column_into`], operators' `PlanInputs::facts`, the
language's fill; review section C), row 13 (programs, symbols, operators, screen, store, scheduler), row 21 (operators'
bound predicate, symbols, screen), row 35 (plan's step shapes, operators' step summary, screen), row 19 in its sharing
half (one `Screens` per request set needs the caller to call `prepare` once: lint's composition), and `9b9ccf7e3b` (the
project-layout and permission witnesses: the screen side is here, the rows come from execute's port).

## 8. Benchmarks that cover it
- **The lint images** (`vec`, `vec_ts`, `vec_rust`, `tm`; `crates/ryo/crates/executor/benches/lint_image`) run
  the screen end to end through the SDK and name nothing here. The "switched off" figures (+30% CPU on fastapi and
  dagster, +14% on the check; screening 9 to 13% of CPU) are recorded in `discovery-inputs/review-performance.md:24`;
  how the screen was switched off for them is not checked. FACT 29 Nov: by the probe branch's env switch, not a build switch (section 11).
- **Counters.** The driver's `Clock` (`screen`, `bound_proofs`, `bulk_screen_files`, `exact_inputs`, `skipped`,
  `certified`, `literal_positions`, `requirement_programs`) is printed as one `CHECK_SESSION` line
  (`CS/replay.rs:278`) and read by scripts in the evidence repository (`build/redo-lowering/scripts/pay-screen.sh`,
  `pair-stages.sh`, `pay-probes.sh` and others found by `grep -l CHECK_SESSION`). After the draft execute keeps the
  clock: it times the `screen` call and counts verdicts by kind, so the printed names can stay.
- **Diagnostics** behind the `pair-diagnostics` feature (`crates/ryo/crates/executor/Cargo.toml:50`) and the
  environment variables `VEC_PAIR_METER`, `VEC_PAIR_TRACE`, `VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP`
  (`pair_summary.rs:1711`, `:1772`, `:1877`; `cost.rs:244`): they move with the code as a feature of this crate and
  are read inside it; nothing public is needed for them. [changed: RECHECK 29 Nov: N53 (profiling-beads/9-screen.md, Removed profiling code; profiling.md 1.1 rule 4): withdrawn: the feature and the five switches stay behind with build 139; the phase clock becomes the `screen.prepare.*` points, `Meter`/`Sample` and `const PROFILE` are dropped (moves.tsv rows 3, 33, 40, 44, 57, 66), and the PAY counts are measured out of process by crate]
- **Parity and pair counts** in the landing gate (step 4, `build/ports/landing/landing-gate.sh:18-19`, timing
  pairs) and the parity counts in the check-in table measure the screen's effect but name no type.
- No micro-benchmark of the screen exists on either side; none is proposed (the images are the measure). [changed: RECHECK 29 Nov: N36: withdrawn by PROFILING 29 Nov: `benches/performance.rs` drives both use cases and the three injected parts through their public `new` with `Kit::all_off()` (brief.md item 9, BENCH)]

## 9. Checks
IMPORTS: table, tree, symbols, relations, operators, plan, programs, language, measure
[changed: PROFILING 29 Nov: IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments` (profiling-beads/; PATTERN.md section 9)]
CROSSED: per file
- Directions: application may import domain and outbound. `table`, `tree` (Made 28 Nov: `TreeRead`), `symbols`,
  `relations`, `operators`, `plan`, `programs` are domain; `language` is outbound. It imports neither `execute` nor `project` (screen < execute <
  project). In the public signatures `table`, `tree`, `symbols`, `relations`, `operators` (`RuleOrdinal`), `programs` and
  `language` appear; `plan` is used inside (the plan's step types), as is each operator's screening meaning.
- Same-layer import (review B10): execute imports this crate, an application -> application edge PLAN section 4 does
  not allow and `check-graph.py`'s MAY does. The draft assumes the owner ratifies "same-layer imports allowed when
  acyclic" (decision 6); this crate itself imports no application crate.
- Layout words: none in a signature. The tip's `&[u64]` masks (`exact_locations`, `selected`), `Rc<Vec<u64>>`
  (`Bits`), `FactColumn` columns and the `NodeTable` type are absent; nodes cross as `NodeSet` and `Position`, cells
  as `CellWord` columns copied into the screen's own `Vec` [ADV: was "through the store's reader"].
- [changed: REVIEW 29 Nov: J3 (M14, M15): `prepare_screens` per worker per language; `screen` twice per file (`Contents`, then `Checks`)] Crossing: `prepare` per language per request set; `screen` per file (all pairs of the file in one call); the port
  per relation per file. The tree is read through `TreeRead`: set calls (`ids_of_kind`, `ids_of_field`) dominate,
  but the witness walks call `parent_of` / `children_of` per node, as every tree kernel does; the type is fixed at
  compile time (`F: ScreenFile` [ADV: no `S`]), so no call is virtual. [NOCOPY 28 Nov] Fact cells are read in place through the
  reader `facts` lends (one call per relation per file, a cursor per column), or scanned in place by `any_word`; no column is
  copied into the screen (was [ADV]: one column per call into the screen's `Vec`, `column_into`).
- `TreeRead` (now `domain/tree`'s, Made 28 Nov) carries the four reads the screen makes today: `kinds_present` (one set
  of the kinds in the file, `pair_skip.rs:390`), `decoded_of`, `embedded_segments`, and `starting_at`/`ending_at` for  [changed: RECHECK-SHARED 29 Nov: D4: `decoded_of` and `embedded_segments` are on `ryo_tree::TreeText`, `TreeRead`'s supertrait (tree split by concept), so `type Tree: TreeRead` still reaches all four; nothing in the screen changes]
  `starts`/`ends` (`first.rs:49`). Met (item 4).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)
1. **Where each operator's screening meaning lives.** Example: `Builder::step` (`X/pair_summary.rs:1335-1622`)
   switches over every plan step a third time (after `Exec::step` and `Exec::schema`); main had the coarse form as a
   designed contract, `PresenceMask` (`AllOf`, `AnyOf`, `Always` per operator, `execution_domain/.../service.rs:219`),
   read by nobody and deleted at `c46607e439`. Why: one definition per operator; the operators crate (domain) cannot
   import the screen (application), so the description must be an operators type the screen interprets. What we
   get: a new operator is screened by declaring its meaning in its own folder. [ADV: options restated against the
   operators listing, which already drafts `PreparedProgram::{gate, summary}` with `Gate { AllOf, AnyOf, Never }` and
   `StepSummary { gate, columns: [ColumnOrigin] }`, and rejects a per-operator `Screening` because the tip's `Builder`
   is language-aware (operators sheet 5a(3))]. Options: (a) the screen keeps its own switch over every step;
   (b) operators exports main's `PresenceMask` only (loses the column and text tracking that rows 21 and 35 rely on);
   (c) operators' `Gate` (main's `PresenceMask` restored) and `StepSummary` carry the operator's part, and the screen
   keeps its witness algebra (`Domain`, `Need`) and the language-aware arms (selects over kinds, fields, words,
   patterns) private, reading each node's typed call and inputs from the plan. (c) needs operators to add
   `PreparedProgram::call(node)` and `PreparedProgram::inputs(node)` (adversarial-review.md, needs other sheets 1).
   **Recommend (c).**
   Accepted 29 Nov (owner: accept all picks for now): each operator's "can this produce rows" lives in operators (`Gate`, the step summary); the screen keeps only its language-aware part.
2. **Whether the screen may answer a rule.** Example: `exact_locations` (`CS/pairs.rs:371`) feeds
   `publish_locations` (`X/check_session.rs:1305`), so a rule is answered from the tree without evaluation. Why: with
   it, "Owns" reads "can produce a row, and which"; without it the screen is a pure filter. What we get by keeping
   it: the certified pairs are never evaluated (the rows trace counts 387 of 7,379 pairs certified on one run,
   `discovery-inputs/rows-trace.md:90`); the cost is a second way to make rows, with no test today. **Recommend:
   keep `Verdict::Answered`, the screen gives the nodes and execute writes the rows; add the missing case table
   (section 6) with the crate.** Made 28 Nov (owner: make it now): kept; the case table (answered rows equal the
   evaluated rows) is one of this crate's contract tests, written in the same landing.
3. **Prepared once and shared by every worker.** Example: `Retained` lives in each shard's `ReaderState`
   (`X/check_session.rs:846`) and `Program` holds a `RefCell` (`pair_summary.rs:110`), so it is neither `Send` nor
   shared; clause words are bound by `run.sym` per worker (`X/check_session.rs:966`). Why: parked row 13 (many
   workers) failed on per-worker state; row 35 measured preparation at 0.045 to 0.05 CPU-s per set, paid again per
   shard. What we get: one `Screens` for the request, words bound once into a frozen layer of `Programs::symbols()`
   kept as `Screens::symbols()`, from which every worker of the language layers (symbols sheet, decision 2, option B;
   [ADV] execute's `open` must layer from it, adversarial-review.md, needs other sheets 2). **Recommend yes.**
   Accepted 29 Nov (owner: accept all picks for now): prepare once per language and share it across workers.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M14): prepared per worker at execute's `open`, its clause words bound into the worker's dictionary, as build 139's `Retained` per `ReaderState` (`check_session.rs:843-847`, `:904`; `pairs.rs:427-436`); one shared `Screens` is a later perf iteration. The pick above is withdrawn.]
4. **One call per file, with fills through the port.** Example: today two screens run with the fill between them
   (`FileSummary::excludes` at `:1175`, the fill at `:1223`, `Checks::exclude` at `:1286`), and a two-step fill was
   tried and reverted (`1cfebbdfe3`, `d0b8ea76b6`). Why: two calls would make execute own the order of the screen's
   own steps. What we get: execute fills `Screens::asked_first` in one provider call, then calls `screen` once; any
   other relation is filled when the screen first asks for it through `facts` [NOCOPY 28 Nov; ADV: `column_into`]. **Recommend one call.**
   Accepted 29 Nov (owner: accept all picks for now): one `screen` call per file, fills on demand.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M15): two calls with execute's fill between them, as today: the contents screen (`check_session.rs:1175`), the fill (`:1223`), the checks screen (`:1286`); one call with fills on demand is a later perf iteration. The pick above is withdrawn.]
5. **Rule applicability stays out.** Example: the tip skips accepted-syntax rules on a rejected file in the driver
   (`X/check_session.rs:1161-1171`) and reports them as skipped with a reason; main did it in `core`
   (`gate_rules`, `gating/service.rs:90`). Why: it is a property of the rule and the file's parse, reported to the
   user ("skipped: syntax rejected"), not a proof about rows. What we get: `Verdict` stays about rows; execute keeps
   the gate and its report. **Recommend: execute owns applicability.**
   Accepted 29 Nov (owner: accept all picks for now): "does this rule apply to this file at all" stays in `execute`.

6. **Same-layer imports (review B10).** Example: execute's `ScanUseCaseImpl::new(Sc: ScreenUseCase, ..)` and its
   `ScanInputs.screens: &Screens` import this crate, application -> application; PLAN section 4 allows application to
   import domain and outbound only, while `checks/check-graph.py` allows it. Why: the screen is called from inside the
   file's lend (execute decision 1), so execute must name it; the alternative is a port execute declares and this crate
   implements, a trait with one implementation. What we get by ratifying: the drafts stand as written and the graph
   stays acyclic (screen < execute < project). **Recommend (the review's first option): ratify "same-layer imports
   allowed when acyclic" and write it into PLAN section 4.**
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`execute` calls `screen`), written into the plan's import rules.

7. **How the screen's clause words reach the worker's dictionary** (REVIEW 29 Nov, A4/A5; mechanisms.md M8, M12, M14). Example:
   build 139 seeds each shard's `run` with the declared words (`check_session.rs:883-893`), then binds the screen's
   clause words into it with `run.sym` (`BoundSummary::bind(.., |word| run.sym(word))`, `:966`), in the same set-up where
   it binds the programs (`:951-991`). So a clause word and a file word with one text have one number. Why: M14 prepares
   the screens per worker, but PATTERN.md rule 3 says no call takes a dictionary layer as an argument. Options:
   (a) `prepare_screens` freezes `Programs::symbols()` plus the clause words into a public `Screens::symbols()`, and
   execute's `open` makes the worker's dictionary from it. This no longer fits: programs' re-review makes the worker's
   `BoundPrograms` with `Bind::bind(.., &mut impl Intern)` into that dictionary, and the screens need `BoundPrograms`.
   (b) `prepare_screens(&Programs, &BoundPrograms, ScreenTarget, &mut impl ryo_symbols::Intern)` interns into the worker's
   dictionary, as `run.sym` does. Programs' `Bind::bind` and operators' `prepare` take the same lent dictionary, and
   execute's `ScratchParts` lends it to lint (D15, accepted).
   What we get with (b): build 139's mechanism and ids, one rule for the three per-worker preparations. The cost is a
   per-worker exception to PATTERN.md rule 3 for interning at preparation. **Recommend (b)**: the listing is drafted to it.
   The owner should confirm the exception once, for programs, operators and screen together.
   Accepted 29 Nov (owner: "sure whatever those look fine"): `prepare_screens` writes the screen's own words into the worker's dictionary it is lent, as build 139 does; the lend is PATTERN.md section 7's "lent within one call, never kept" (pick 1), no further exception.

## 11. Not checked
- Quotes: all 61 `@rev:path:line` quotes in this sheet were re-checked by script against `git show "REV:PATH" |
  sed -n 'Np'` (exact line text once the code block's own indentation is removed): 61 match, 0 differ. [ADV] The
  review added no quote; all 61 re-checked again by script on 28 Nov (61 match), and check-quotes.py passes. Prose references written `path:line`
  without `@` (for example `CS/frontier.rs:93`, `tastemaker.toml:105`, `review-performance.md:24`) were checked by
  hand one at a time, except the evidence-repository script names in section 8, which were found by `grep -l` only.
- The bodies of `pair_summary/exact.rs` (1,061 lines), `pair_checks.rs` lines 400-1160 (the witness evaluator) and
  `Builder::step` were not read line by line. So whether every `Need` and `Domain` variant can be driven by
  operators' `Gate`/`StepSummary` plus the node's call and inputs (decision 1, option c [ADV]) is a claim, not a finding. FACT 29 Nov: `Builder::step` read arm by arm (`@2a207464c:crates/ryo/crates/executor/src/pair_summary.rs:1335` to :1622): every arm reads only the step itself (its arguments, and `conjuncts`, which `conjuncts(step)` derives from the step, :1681), its inputs' summaries, and for two arms the input steps (`Antijoin`'s `rejected_filter(j, steps, ..)` :1440, `Axis`'s `steps[a.relation.0]` a native child base :1497); the language-aware parts (`native`, `CHILD`, `regex`, `symbol`, `syntax_symbols`) are the screen's. So option (c) holds: `Gate`/`StepSummary` for the pass-through arms, `PreparedProgram::call` and `inputs` (the node's and its inputs') for `Select`, `Capture`, `Axis`, `SourceMatches`, `GroupCount`, `Rows`; `Need` and `Domain` are made there and read only by the screen's own `exact.rs` and `pair_checks.rs` (mechanisms.md M39). [changed: FACT 29 Nov: was "a claim, not a finding"]
- [ADV] Not shown: how a rule's cut steps (`Crossing.step: StepNumber`, plan api.txt:59) map to `PlanNodeId`s of
  `Programs::plan()`, and whether `Crossing.nodes` carries the file-local origin steps the tip reads as
  `Partition.domains`/`reach` (`CS/pairs.rs:406-416`); both are needs on plan/programs (adversarial-review.md). FACT 29 Nov: see domain/operators/sheet.md section 11 (U-STEP): a rule's `StepNumber` is not its merged node: build 139 maps each program step to the worker's merged plan through `Bound.slots` (`check_session/shared.rs:43-52`), an equal step of two rules sharing one slot; the screen, prepared per worker at `open` (M14), takes that map there.
- [ADV] Not measured: `any_word` against the tip's `any_symbol`, and one witness program per language against the tip's
  one per admitted set (`Retained::merged`); per-file work stays bounded by the active pairs' `selected` mask.
- The perf rows are quoted from `perf-gains.tsv`; no measurement was taken. Whether sharing one `Screens` across
  workers keeps the tip's speed (the per-worker `SymbolMatches` cache becomes per worker over shared symbols) is
  not measured. MOOT 29 Nov: mechanisms.md M14 reverted the shared `Screens`: each worker prepares its own at `open`, as build 139 does, so there is no sharing to measure. [changed: MOOT 29 Nov]
- Settled since the first draft: the programs sheet lends `Programs::plan()` and `Programs::cut(RuleOrdinal)`, and
  the key is operators' `RuleOrdinal`; `ryo_language::SourceWords` is on the language listing. `FunctionsItem` for the
  operators sheet is still a name from Appendix A, not checked against that listing.
- The binding vs program distinction: the tip keys a screen by (program, target steps, cut domains) per binding
  (`CS/pairs.rs:448-453`); hosted relations make two bindings of one program. `RuleOrdinal` is one per binding only
  if one load has one set of host declarations, which the programs sheet assumes and does not prove (execute sheet 11
  says the same).
- `reader_run/packet.rs` (689 lines, 4 tests) was placed with execute (it is the file's fact packet; the screen uses
  only `has_rows`, `any_symbol`, `columns`); not read in full. FACT 29 Nov: confirmed by every `packet.` call in the screen's 16 tip files (`check_session/pairs.rs`, `pair_summary*`, `pair_checks*`, `pair_skip.rs`): `has_rows`, `any_symbol`, `columns`, once each; `Packet`'s other public calls (`fill_numbered`, `fill_into`, `table`, `operator_columns`, `view`, `partial`, `@2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:153-421`) are execute's per-file fill. [changed: FACT 29 Nov: was "not read in full"]
- Lines with tests of the main precursors were not counted; whether anything on main reads `PresenceMask` through a
  path `git grep "\bpresence\b"` cannot see (a macro) is not checked. FACT 29 Nov: no macro hides one: no file naming `presence` at f4ae3bd802 has a `macro_rules`, and `crates/ryo` uses no `paste!` (`git grep`); `PresenceMask`'s only reader is the test `conformance_emptied/test.rs:89-121` (each operator's presence rests on its kernel), carried in domain/operators/tests.tsv:223. `execution_domain/src/domain/operator/contract/` is 1,677 lines with tests, 199 of them in tests. [changed: FACT 29 Nov: was "not counted", "not checked"]
- How the "+30% switched off" figure was produced, and whether a build switch exists for it, is not checked. FACT 29 Nov: produced on the never-merged probe branch `claude/s2-simplify-probe` (e9dcfa059; its commits 4759a077ba and 76467a9996 add the env switches `RYO_PROBE_NO_SCREEN` and `RYO_PROBE_NO_WITNESSES`), 7 interleaved pairs, arm "no witnesses at all": fastapi +29.9%, dagster +30.3%, the Tastemaker check +14.3% (`build/codex/typescript/INBOX.md:5766-5777` in the evidence repository). Build 139 has no such switch (`git grep RYO_PROBE 2a207464c`: none). [changed: FACT 29 Nov: was "not checked"]
- No `tm check` was run on a skeleton; whether `Option<&[Symbol]>` and the bare `bool` fields of `Completeness` and
  `Offered` pass the nominal-type rules is not checked.
- The four missing tree reads (section 9) were found by `grep -o 'node_table::[a-z_]+'` over the screening files;
  calls through other paths were not looked for. FACT 29 Nov: looked for: in the screen's tip files (its moves.tsv sources) every tree call is a `node_table::` free function (method calls on `t`, `tree`, `table` reach no `NodeTable`): `ids_of_kind` 8, `parent_of` 5, `element_count` 4, `children_of` 4, `ids_of_field` 3, `decoded_of` 2, `kinds_present`, `embedded_segments`, and `starts`/`ends` in `@2a207464c:crates/ryo/crates/executor/src/first.rs`; `builder`, `enter_node`, `leave_node`, `finished` are in the test `projection_keeps_codes_outside_the_dense_prefix`. All are on `TreeRead`. [changed: FACT 29 Nov: was "not looked for"]

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- Execute's `open` prepares the screens per worker, after `Bind::bind`, over that worker's `BoundPrograms` and dictionary (M14); lint's `ScreensPort` is gone, and `PrepareScreensUseCase` is held by execute's `ScanEnv::PrepareScreens`. The screen reads `BoundPrograms::{plan, reads, crossings, emit}` (programs' item 2), never `Programs::plan` or `Programs::reads(rule, language)`, which programs withdrew; `Crossing.bound`, not `Crossing.rows`, and `StepNodes::node` for a crossing's step (plan's item 3). It reads `PreparedProgram::summary` and `StepSummary` (operators' item 3). The lend of the worker's dictionary into `prepare_screens` is DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) screen 9.7.
- gate-outcome.md row 13 no longer names this crate (a later perf iteration); `test-only-features` lists `idiomatic-sh-ryo-screen/fixtures` (tm-entries.md 6a).

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.9; locked spec profiling-beads/9-screen.md; PATTERN.md section 9)

Takes the kit: `PrepareScreensUseCaseImpl::new`, `ScreenUseCaseImpl::new`, `PriceService::new`, `ClausesService::new`, `WitnessRunService::new` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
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

Swappable parts injected through `new`: prepare phase "arrange": cost order, then `paths::compile`; contents pass (`FileSummary::excludes`); checks pass (`Checks::exclude`).

Landing-gate lines (per-step points):
- `screen.screen.contents`, `screen.contents.populate` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- The two injected per-file seams (`Clauses::contents`, `WitnessRun::checks`, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]

Kit and private services (RECHECK 29 Nov: N49; PATTERN.md section 9 rule 1, "hands a clone to nothing it builds"): the twelve crate-private unit services (`ScreeningService`, `SummarizeService`, `AtomsService`, `FiltersService`, `SelectionsService`, `WitnessProgramService`, `OptimizeService`, `ProjectionsService`, `PredicatesService`, `GuardsService`, `CertifyService`, `EvaluateService`) take no kit; each point is entered by the holder that calls them: the `screen.prepare.*` points but `arrange` by `PrepareScreensUseCaseImpl`, `screen.prepare.arrange` by `PriceService`, `screen.screen.contents` and `screen.contents.populate` by `ClausesService`, `screen.screen.checks` and `screen.checks.*` by `WitnessRunService`. profiling-beads/9-screen.md:47-50 (each gains `pub(crate) fn new(I)` from a clone of the kit) is not followed here; reported as a shared-file change.
