# plan: one page

**What it does.** When rules load, lowers each pack of the request once and splits it into one plan per rule, and decides
up front what each rule's plan needs: which steps run per file, what crosses between files, and which kind words are
unknown. Each worker then merges the plans of its rules into one program through `logical`, so equal steps run once.
[changed: REVIEW 29 Nov: J3, M9: was "turns every rule program of the request into one plan of shared steps"]

**Where that code is today.** Spread over four places, none a crate of its own: the lowering and its passes in the
query language (2,951 lines), the kind check there (197), the plan's types inside `values` (about 125 of a 1,901-line
module), and the executor's driver of the lowering, its late cut and its kind refusal (806 lines, the cut with no
tests). About 5,900 lines. The new crate holds all of it as one value computed once, when rules load.



**How it is measured.** Its services take the measuring kit through `new` (`LowerService::new`, `PassesService::new`, `PartitionService::new`) and call it at 12 named points (`plan.lower`, `plan.lower.pack`, `plan.expansion`, `plan.typing`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (2). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. One public
concept, `lower/`, behind one interface; five crate-private concepts do its work (expansion, typing, passes, kind check,
partition), each behind its own `pub(crate)` trait.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// src/lower/interface.rs. `programs` calls it when rules load; `validate` and `query run` call `judge`.
pub trait Lower: Send + Sync {
    /// Once per request: every pack in, each lowered alone, one plan per rule out, each rule's typed checks, cut and kind check inside.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Once per worker (at execute's `open`): merge the given rules' plans into one program, equal steps one node,
    /// and hand `then` the program and each rule step's node.
    fn logical<T>(&self, plan: &Plan, rules: &[RuleOrdinal], then: impl FnOnce(&LogicalProgram<'_>, &StepNodes) -> T) -> T;  // REVIEW 29 Nov: M9
    /// Once per query: its steps and headings, or why it cannot be planned.
    fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError>;
}
// Why this shape: its callers (programs once per load and once per worker; validate and `query run` once per query) ask
// for exactly these three; crossed per load, per worker or per query, never per file; a test gets a `Lower` answering a fixed `Plan`, or the real
// service over fixture catalogs; a second backend (one plan per rule, no step sharing, as an oracle that sharing
// changes no finding) fits it unchanged; named enums replace every `Option`.
// src/lower/types.rs. What goes in.
pub struct LowerRequest<'a> { packs: &'a [PackPrograms], hosted: &'a [HostedRelation],
                              declared: &'a [DeclaredShape], kinds: &'a KindVocabularies }   // each pack lowered alone (M9)
pub struct ContextTable { relation: RelationName, columns: Vec<ColumnName>, entries: Vec<ContextEntry> }  // REVIEW 29 Nov: B5, was `rows`
pub struct ContextEntry(Vec<ContextValue>);    pub struct ContextValue(Box<str>);        // was `ContextCell`
pub struct PackRule { rule: RuleId, source: QuerySourceId, program: RuleProgram, role: RuleRole }
pub enum RuleRole { Emits, Observed }          // Observed: lowered for another rule, never reported
// What comes out.
pub struct Plan { relations: Vec<RelationName>, rules: Vec<PlannedRule>, unplanned: Vec<UnplannedRule> }
pub struct PlannedRule { rule: RuleOrdinal, steps: Vec<OperatorCall>, emit: RuleEmit, cut: RuleCut, slice: RuleSlice }
                                               // REVIEW 29 Nov: M9: `steps` is the rule's own plan, numbered from 0
pub struct StepNodes { .. }                    // lower/step_nodes/value.rs: build 139's `Bound.slots`
impl StepNodes { pub fn node(&self, rule: RuleOrdinal, step: StepNumber) -> PlanNodeId; }
pub struct UnplannedRule { rule: RuleOrdinal, reason: PlanError }
pub struct JudgedQuery { steps: StepCount, headings: Vec<ColumnName> }
// src/partition/types.rs. Each rule's cut, decided at load.
pub enum RuleCut { FileLocal, ProjectOnly, Split(Cut) }
pub struct Cut { steps: Vec<StepScope>, crossing: Vec<Crossing>, emit: StepScope }
pub struct Crossing { step: StepNumber, columns: ColumnSet, keys: Vec<CrossingKey>,
                      bound: CrossingBound, subject: SubjectScope }      // REVIEW 29 Nov: B5, was `rows: CrossingRows`
pub enum CrossingBound { All, KeyedBy { column, nodes: NodeDemand }, Reachable(NodeDemand), BelowAncestorDomain(StepNumber) }
pub enum RuleSlice { Sliced(FileSlice), Unsliced }
// src/lower/errors.rs
pub enum PlanError { MissingEmit, UnknownKind(UnknownKind), Unplanned(PlanLoweringError), Refused(CheckError) }
```

### PORTS

```rust
// none
```

### FACTORIES (not a contract)

```rust
// src/lower/service.rs. How an edge builds it, once; the collaborators one environment (form B), never `dyn`.
pub struct LowerService<E>;                                                    // REVIEW 29 Nov: J3, was <C, R, O>
impl<E: LowerEnv> LowerService<E> { pub fn new(compare: E::Compare, catalog: E::Catalog, operators: E::Operators,
    passes: E::Passes, partition: E::Partition, instruments: E::Instruments) -> Self; }
impl<E: LowerEnv> Lower for LowerService<E> {}
pub trait LowerEnv: Send + Sync {
    type Compare: ryo_operators::Compare + Send + Sync;
    type Catalog: ryo_relations::Catalog + Send + Sync;
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
    type Passes: Passes;              // the marking passes, swappable (build 139's: PassesService)
    type Partition: Partition;        // the cut, swappable (build 139's: PartitionService)
    type Instruments: ryo_measure::Instruments;
}
// The two seams, crossed per pack and per rule at load; their services take the kit.
pub trait Passes: Send + Sync { fn mark(&self, steps: &mut Steps); }
pub trait Partition: Send + Sync { fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule; }
pub struct PassesService<I>;    impl<I: Instruments> PassesService<I> { pub fn new(instruments: I) -> Self; }
pub struct PartitionService<I>; impl<I: Instruments> PartitionService<I> { pub fn new(instruments: I) -> Self; }
// The points (lower/types.rs): PlanPoint, 12 variants (`plan.lower` ..), From<PlanPoint> for PointName.
```
[changed: RECHECK 29 Nov: J3: the factories showed `new(compare, catalog, operators)`; the listing injects the passes, the cut and
the kit (api.txt:162-205)]

Why `Refused(CheckError)`: a refusal that needs an input's columns is decided in plan, by the private `typing` concept,
and answered as ryoql's own located `CheckError` (built by `From<LocatedFault> for CheckError`), so validate and
`query run` print the same bytes as today through ryoql's `RefusedQuery`.

The private three, each `pub(crate) trait` + service, crossed once per load per rule or per step: `Expansion` (numbered,
hash-consed steps; argument reading with its faults; each fragment's source frame), `Typing` (each step's typed
columns, once, beside the step), `KindCheck` (each rule's first unknown kind word). `Passes` (semijoins, counts, axes with
pushdown) and `Partition` (each rule's cut and slice) are public and injected (above), so an edge or a test can swap them.
Why: one responsibility each of the one lowering; each tested from a hand-built `Steps`. [changed: RECHECK 29 Nov: J3: was
"The private five", with `Passes` and `Partition` crate-private]

## The contract: what it promises

1. **One lowering per pack, one plan per rule.** `lower` takes every pack at once and lowers each once, alone; each rule
   gets its own plan, and `logical` merges a worker's rules so equal steps are one node, as build 139 does (M9).
   [changed: REVIEW 29 Nov: M9: was "One plan per request ... no caller merges plans again"]
2. **Everything is decided before the first file.** Each rule's cut (runs per file, only in the cross-file phase, or
   split between them, and what crosses) is in the plan; nothing is worked out per worker, file or row.
3. **A rule it cannot plan is named, not dropped.** It lands in `unplanned` with a typed reason whose message text
   matches today's byte for byte, an unknown kind word included.
4. **One lowering, one path.** The typed checks run in `lower` and `judge` alike; ryoql's older lowering is gone.
5. **Step numbers are a promise.** Relation input n is `relations[n]`, and a rule's step n is node
   `StepNodes::node(rule, n)` of the program `logical` wrote, so later crates map them without a table of their own.
   [changed: REVIEW 29 Nov: M9: was "step n is operators' node n"]
6. **It knows no storage.** The plan speaks of steps, columns and keys, never of rows, cells or table layout.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `plan` may depend on exactly 5 crates (`table`, `symbols`, `relations`, `operators`, `ryoql`); any other import fails to build. Thread-safety (`Send`/`Sync`) is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker: the `domain` spec (`idiomatic.arch/domain@0.1.0`, entry `domain-plan`) | Each concept is a directory with `interface.rs` (one trait named for it, no default bodies: `no-default-trait-methods`) and `service.rs` (impls only: concept 0.2.0 `service-shape`); files named by primitive; `<concept>.rs` holds only `mod` lines (`part-module`); `lib.rs` only `mod` and `pub use` (`root-declares`); no `inbound`/`outbound`/`domain`/`use_cases` folder (`no-hex-folders`); only domain crates as dependencies (`domain-dependencies`); no I/O (`io-at-boundary`); every file reached (`orphan-rust-files`). Plus `crate-plan`, the allowlist entry, and the workspace rule `static-domain-interfaces` (no `dyn` domain interface). | pre-commit and CI |
| Contract tests in the crate | Carried: the 6 pass tests (7 rows). Restated: the 2 operator-name tests, the typed checks' rows against `judge` (one per refusal), main's 20 kind-check rows, main's 6 cut rows and 2 scope rows. New: the three `RuleCut` cases; the cut with planted bugs; the split per rule and the merge (M9); literal sharing; `Observed` gives today's marks; the service through test fakes of its three collaborators (REVIEW 29 Nov, C7). | the crate's tests |
| The gate against build 139 | Same findings on all twelve workloads; validate and `query run` answers byte-identical except the named classes (design-ryoql-lowering.md section 3); no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); instructions in this crate no more than 0.2% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Who decides which steps run per file and what crosses? **The plan decides it when rules load, with operators telling
   it a step's output columns without running it.** The biggest memory gain on record (dagster 1,245 → 477 MiB) rests on this.
   Accepted 29 Nov (owner: accept all picks for now): the plan decides at load which steps run per file and what crosses, with operators telling it a step's output columns without running it.
2. Who owns the step type? **Operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut`, and reads a written call's arguments itself** (design-ryoql-lowering.md decision C).
   Accepted 29 Nov (owner: accept all picks for now): operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut` and reads a written call's arguments itself.
3. Who builds the `query validate` report? **`plan` answers only steps, headings or the refusal; the validate command
   assembles the report.**
   Accepted 29 Nov (owner: accept all picks for now): plan answers only steps, headings or the refusal; inbound/validate assembles the `query validate` report.
4. One plan for the whole pack downstream. Settled by review B4: **one pack plan**; no per-rule subset is offered.
   [changed: REVIEW 29 Nov: MOVE (mechanisms.md M9, REVERT; owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"): each pack lowered alone and split per query at load (`lower.rs:175-204`, as `PlannedRule.steps`), merged per worker at execute's `open` through `logical` (`shared.rs:42-63`), as today; one pack plan is a later perf iteration. The settlement above is withdrawn.]
5. Which old tests come back? **Main's 20 kind-check rows and 8 cut rows, restated, plus a new test of the cut; main's
   tests of its deleted optimizer are recorded as not carried.**
   Accepted 29 Nov (owner: accept all picks for now): main's 20 kind-check rows and 8 cut rows restated, plus a new test of the cut; main's optimizer tests recorded as not carried.
6. Where the cut's operator knowledge lives. Made 28 Nov (owner: make it now): **plan matches the typed operator calls it needs** (select, axis, antijoin, the joins); no per-call read is added to operators.
7. The computed-column stop (design-ryoql-lowering.md A): **type computed columns and keep checking**; up to 694 mutant
   oracle rows change from accepted to refused.
   Accepted 29 Nov (owner: accept all picks for now): computed columns are typed and checking continues (design A); up to 694 mutant oracle rows change from accepted to refused.
8. **Review check A2 for a domain concept.** Example: `Lower` (`src/lower/interface.rs`) has three methods, `lower`,
   `logical` and `judge`, with three callers (programs at load, programs' binding per worker, validate per query).
   REVIEW-CHECKLIST.md A2 reads "each use case is one trait with one method named like it"; PATTERN.md section 2 lets a
   domain concept's one interface hold several methods, and Tastemaker's `use-case-methods` reaches nu-hex use cases only
   (tm-violations.md V36, fixed that way). Why it matters: `lower` and `judge` must run the same typed checks (promise 4,
   one path); three services over one lowering would share every private stage and invite a judge-only path.
   **Recommend: A2 reads, for a domain crate, "one trait per concept, named for its directory, its methods the ones its
   callers ask for"; `Lower` keeps its three methods.** The other way: split `Lower` into `Lower`, `Logical` and `Judge`
   concepts, each with a service and environment, and validate's factory bound changes to `Judge`.
   Accepted 29 Nov (owner: "sure whatever those look fine"): checklist A2 now reads, for a domain crate, "one trait per concept, named for its directory, its methods the ones its callers ask for"; `Lower` keeps its three methods (`lower`, `logical`, `judge`).

## Callers to update

Needs after REVIEW 29 Nov (M9, B5; review.md "Needs other crates"): programs calls `logical(plan, rules, ..)` from its
binding at execute's `open` and keeps `StepNodes` per worker; screen and cross_file map `Crossing.step` through
`StepNodes::node` and read `Crossing.bound: CrossingBound`.

Applied 28 Nov (reconcile): `Crossing.subject` is operators' `SubjectScope`; screen and project follow.

Applied 28 Nov (domain reconcile): `Lower`, `LowerService::new(CompareService::new(), ryo_relations::CatalogService, OperatorCatalogService::new())` in validate (`JudgePort::judge -> JudgedQuery`, `PlanError::Refused` -> `Refused`), lint (`RuleRefusal::Plan(PlanError::Refused(..))`), cli and sdk; operators' sheet says `JudgedQuery.steps`.

**Full detail for a builder:** `sheet.md` and `api.txt`. You don't need them to decide.
