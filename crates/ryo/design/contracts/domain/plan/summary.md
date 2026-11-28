# plan: one page

**What it does.** When rules load, turns every rule program of the request into one plan of shared steps, and decides
up front what that plan needs: which steps run per file, what crosses between files, and which kind words are unknown.

**Where that code is today.** Spread over four places, none a crate of its own: the lowering and its passes in the
query language (2,951 lines), the kind check there (197), the plan's types inside `values` (about 125 of a 1,901-line
module), and the executor's driver of the lowering, its late cut and its kind refusal (806 lines, the cut with no
tests). About 5,900 lines. The new crate holds all of it as one value computed once, when rules load.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// What the crate offers. `programs` calls it when rules load; `validate` calls `judge`.
pub trait LowerUseCase: Send + Sync {
    /// Once per request: every pack in, one plan out, each rule's cut and kind check inside.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Once per request: write the program operators binds, and hand it to `then`.
    fn logical<R>(&self, plan: &Plan, then: impl FnOnce(&LogicalProgram<'_>) -> R) -> R;
    /// Once per `query validate`: the steps one checked query plans to, or why it cannot.
    fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<StepCount, PlanError>;
}

// How an edge builds it, once: the text comparisons the kind check needs are handed in.
impl LowerUseCaseImpl<C: CompareUseCase> { pub fn new(compare: C) -> Self; }

// What goes in.
pub struct LowerRequest<'a> { packs: &'a [PackPrograms], hosted: &'a [HostedRelation],
                              declared: &'a [DeclaredShape], kinds: &'a KindVocabularies }
pub struct PackRule { rule: RuleId, program: RuleProgram, role: RuleRole }
pub enum RuleRole { Emits, Observed }          // Observed: lowered for another rule, never reported

// What comes out, once per request.
pub struct Plan { steps: Vec<OperatorCall>, relations: Vec<RelationName>,
                  rules: Vec<PlannedRule>, unplanned: Vec<UnplannedRule> }
pub struct PlannedRule { rule: RuleOrdinal, emit: RuleEmit, cut: RuleCut, slice: RuleSlice }
pub enum RuleCut { FileLocal, ProjectOnly, Split(Cut) }
pub struct Cut { steps: Vec<StepScope>, crossing: Vec<Crossing>, emit: StepScope }
pub struct Crossing { step: StepNumber, columns: ColumnSet, keys: Vec<CrossingKey>,
                      rows: CrossingRows, subject: SubjectScope }
pub enum CrossingRows { All, KeyedBy { column, nodes: NodeDemand }, Reachable(NodeDemand), BelowAncestorDomain(StepNumber) }
// `subject`: operators' `SubjectScope { AdmittedBy(ColumnNumber), AllRows }`, the same type `PreparedProgram` answers
pub enum RuleSlice { Sliced(FileSlice), Unsliced }
pub struct UnplannedRule { rule: RuleOrdinal, reason: PlanError }
pub enum PlanError { MissingEmit, UnknownKind(UnknownKind), Unplanned(PlanLoweringError) }
```

`C: CompareUseCase` is operators' prefix, suffix, glob and regex test. It is a type parameter, not a `dyn` object, so
the call is fixed at build time; every method runs once per request, so speed does not hang on it.

## The contract: what it promises

1. **One plan per request.** `lower` takes every pack at once; equal steps of different rules are one step, and no
   caller merges plans again.
2. **Everything is decided before the first file.** Each rule's cut (runs per file, only in the cross-file phase, or
   split between them, and what crosses) is in the plan; nothing is worked out per worker, file or row.
3. **A rule it cannot plan is named, not dropped.** It lands in `unplanned` with a typed reason whose message text
   matches today's byte for byte, an unknown kind word included.
4. **Step numbers are a promise.** Step n is operators' node n, and relation input n is `relations[n]`, so later
   crates map them without a table of their own.
5. **It knows no storage.** The plan speaks of steps, columns and keys, never of rows, cells or table layout.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `plan` may depend on exactly 5 crates (`table`, `symbols`, `relations`, `operators`, `ryoql`); any other import fails to build. Thread-safety (`Send`/`Sync`) is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-plan` and `nu-hex-plan` (inside: `inbound` → `application` → `domain`/`outbound`, never back); `layer-order` names this crate; `fact-reads-through-lookup` follows the lowering to its new path. | pre-commit and CI |
| Contract tests in the crate | Carried: the 6 pass tests (7 rows). Restated: the 2 operator-name tests, 3 validate rows against `judge`, main's 20 kind-check rows, main's 6 cut rows and 2 scope rows. New: the three `RuleCut` cases; the cut (scope per step, crossing columns and keys, node demand) with planted bugs; one shared plan; literal sharing; `Observed` gives today's marks. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse; instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Who decides which steps run per file and what crosses? Today the executor works it out late, untested; the old
   design had the planner do it. **The plan decides it when rules load, with operators telling it a step's output
   columns without running it.** The biggest memory gain on record (dagster 1,245 → 477 MiB) rests on this.
2. Who owns the list of operators and the plan's name? **Operators owns the one list of operator calls and their
   arguments; plan owns `Plan`, `PlannedRule` and `Cut`** (`FinishPlan` is renamed `Plan`).
3. Who builds the `query validate` report? **`plan` answers only the step count or the refusal; the validate command
   assembles the report** from the query check and this count. The kind word lists move down to `relations`.
4. Which old tests come back? **Main's 20 kind-check rows and 8 cut rows, restated against the new plan, plus a new
   test of the cut; main's tests of its deleted optimizer are recorded as not carried.**
5. The cut must know which columns each reader reads (a filter, a tree step, an anti-join). Made 28 Nov (owner: make it now): **plan matches
   those few operator kinds itself**, as its passes already do; operators gains no per-call read for it.

## Callers to update

Applied 28 Nov (reconcile). `CrossingSubject` dropped: `Crossing.subject` is operators' `SubjectScope { AdmittedBy(column), AllRows }` (one type; plan's 3 lines gone, listing 70 lines); screen 5s: `Crossing.rows: CrossingRows`; project 5s: `subject_scope` and `AdmittedSubjects`. At the build: no programs sheet line reads `PlannedRule.slice`; its reader matches `RuleSlice::{Sliced, Unsliced}`.

**Full detail for a builder:** `sheet.md` (602 lines) and `api.txt` (144 lines). You don't need them to decide.
