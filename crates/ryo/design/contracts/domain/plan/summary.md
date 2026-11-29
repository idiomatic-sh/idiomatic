# plan: one page

**What it does.** When rules load, turns every rule program of the request into one plan of shared steps, and decides
up front what that plan needs: which steps run per file, what crosses between files, and which kind words are unknown.

**Where that code is today.** Spread over four places, none a crate of its own: the lowering and its passes in the
query language (2,951 lines), the kind check there (197), the plan's types inside `values` (about 125 of a 1,901-line
module), and the executor's driver of the lowering, its late cut and its kind refusal (806 lines, the cut with no
tests). About 5,900 lines. The new crate holds all of it as one value computed once, when rules load.

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match. One public
concept, `lower/`, behind one interface; five crate-private concepts do its work (expansion, typing, passes, kind check,
partition), each behind its own `pub(crate)` trait.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// src/lower/interface.rs. `programs` calls it when rules load; `validate` and `query run` call `judge`.
pub trait Lower: Send + Sync {
    /// Once per request: every pack in, one plan out, each rule's typed checks, cut and kind check inside.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Once per request: write the program operators binds, and hand it to `then`.
    fn logical<T>(&self, plan: &Plan, then: impl FnOnce(&LogicalProgram<'_>) -> T) -> T;  // STUB 28 Nov: `R` -> `T` (LowerService binds `R`)
    /// Once per query: its steps and headings, or why it cannot be planned.
    fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError>;
}
// Why this shape: its callers (programs once per load; validate and `query run` once per query) ask for exactly these
// three; crossed per load or per query, never per file; a test gets a `Lower` answering a fixed `Plan`, or the real
// service over fixture catalogs; a second backend (one plan per rule, no step sharing, as an oracle that sharing
// changes no finding) fits it unchanged; named enums replace every `Option`.
// src/lower/types.rs. What goes in.
pub struct LowerRequest<'a> { packs: &'a [PackPrograms], hosted: &'a [HostedRelation],
                              declared: &'a [DeclaredShape], kinds: &'a KindVocabularies }
pub struct PackRule { rule: RuleId, source: QuerySourceId, program: RuleProgram, role: RuleRole }
pub enum RuleRole { Emits, Observed }          // Observed: lowered for another rule, never reported
// What comes out.
pub struct Plan { steps: Vec<OperatorCall>, relations: Vec<RelationName>,
                  rules: Vec<PlannedRule>, unplanned: Vec<UnplannedRule> }
pub struct PlannedRule { rule: RuleOrdinal, emit: RuleEmit, cut: RuleCut, slice: RuleSlice }
pub struct UnplannedRule { rule: RuleOrdinal, reason: PlanError }
pub struct JudgedQuery { steps: StepCount, headings: Vec<ColumnName> }
// src/partition/types.rs. Each rule's cut, decided at load.
pub enum RuleCut { FileLocal, ProjectOnly, Split(Cut) }
pub struct Cut { steps: Vec<StepScope>, crossing: Vec<Crossing>, emit: StepScope }
pub struct Crossing { step: StepNumber, columns: ColumnSet, keys: Vec<CrossingKey>,
                      rows: CrossingRows, subject: SubjectScope }
pub enum CrossingRows { All, KeyedBy { column, nodes: NodeDemand }, Reachable(NodeDemand), BelowAncestorDomain(StepNumber) }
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
// src/lower/service.rs. How an edge builds it, once; every collaborator a type parameter, never `dyn`.
pub struct LowerService<C: Compare, R: Catalog, O: OperatorCatalog>;
impl LowerService<C, R, O> { pub fn new(compare: C, catalog: R, operators: O) -> Self; }
// Added by the surface pass (bead .115): in api.txt, not shown on this page before.
pub trait LowerEnv: Send + Sync {
    type Compare: ryo_operators::Compare + Send + Sync;
    type Catalog: ryo_relations::Catalog + Send + Sync;
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
}
```

Why `Refused(CheckError)`: a refusal that needs an input's columns is decided in plan, by the private `typing` concept,
and answered as ryoql's own located `CheckError` (built by `From<LocatedFault> for CheckError`), so validate and
`query run` print the same bytes as today through ryoql's `RefusedQuery`.

The private five, each `pub(crate) trait` + service, crossed once per load per rule or per step: `Expansion` (numbered,
hash-consed steps; argument reading with its faults; each fragment's source frame), `Typing` (each step's typed
columns, once, beside the step), `Passes` (pushdown and axis marks), `KindCheck` (each rule's first unknown kind word),
`Partition` (each rule's cut and slice). Why: one responsibility each of the one lowering; each tested from a hand-built
`Steps`.

## The contract: what it promises

1. **One plan per request.** `lower` takes every pack at once; equal steps of different rules are one step, and no
   caller merges plans again.
2. **Everything is decided before the first file.** Each rule's cut (runs per file, only in the cross-file phase, or
   split between them, and what crosses) is in the plan; nothing is worked out per worker, file or row.
3. **A rule it cannot plan is named, not dropped.** It lands in `unplanned` with a typed reason whose message text
   matches today's byte for byte, an unknown kind word included.
4. **One lowering, one path.** The typed checks run in `lower` and `judge` alike; ryoql's older lowering is gone.
5. **Step numbers are a promise.** Step n is operators' node n, and relation input n is `relations[n]`, so later
   crates map them without a table of their own.
6. **It knows no storage.** The plan speaks of steps, columns and keys, never of rows, cells or table layout.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `plan` may depend on exactly 5 crates (`table`, `symbols`, `relations`, `operators`, `ryoql`); any other import fails to build. Thread-safety (`Send`/`Sync`) is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker: the `domain` spec (`idiomatic.arch/domain@0.1.0`, entry `domain-plan`) | Each concept is a directory with `interface.rs` (one trait named for it, no default bodies: `no-default-trait-methods`) and `service.rs` (impls only: concept 0.2.0 `service-shape`); files named by primitive; `<concept>.rs` holds only `mod` lines (`part-module`); `lib.rs` only `mod` and `pub use` (`root-declares`); no `inbound`/`outbound`/`domain`/`use_cases` folder (`no-hex-folders`); only domain crates as dependencies (`domain-dependencies`); no I/O (`io-at-boundary`); every file reached (`orphan-rust-files`). Plus `crate-plan`, the allowlist entry, and the workspace rule `static-domain-interfaces` (no `dyn` domain interface). | pre-commit and CI |
| Contract tests in the crate | Carried: the 6 pass tests (7 rows). Restated: the 2 operator-name tests, the typed checks' rows against `judge` (one per refusal), main's 20 kind-check rows, main's 6 cut rows and 2 scope rows. New: the three `RuleCut` cases; the cut with planted bugs; one shared plan; literal sharing; `Observed` gives today's marks. | the crate's tests |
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
5. Which old tests come back? **Main's 20 kind-check rows and 8 cut rows, restated, plus a new test of the cut; main's
   tests of its deleted optimizer are recorded as not carried.**
   Accepted 29 Nov (owner: accept all picks for now): main's 20 kind-check rows and 8 cut rows restated, plus a new test of the cut; main's optimizer tests recorded as not carried.
6. Where the cut's operator knowledge lives. Made 28 Nov (owner: make it now): **plan matches the typed operator calls it needs** (select, axis, antijoin, the joins); no per-call read is added to operators.
7. The computed-column stop (design-ryoql-lowering.md A): **type computed columns and keep checking**; up to 694 mutant
   oracle rows change from accepted to refused.
   Accepted 29 Nov (owner: accept all picks for now): computed columns are typed and checking continues (design A); up to 694 mutant oracle rows change from accepted to refused.

## Callers to update

Applied 28 Nov (reconcile): `Crossing.subject` is operators' `SubjectScope`; screen and project follow.

Applied 28 Nov (domain reconcile): `Lower`, `LowerService::new(CompareService::new(), ryo_relations::CatalogService, OperatorCatalogService::new())` in validate (`JudgePort::judge -> JudgedQuery`, `PlanError::Refused` -> `Refused`), lint (`RuleRefusal::Plan(PlanError::Refused(..))`), cli and sdk; operators' sheet says `JudgedQuery.steps`.

**Full detail for a builder:** `sheet.md` and `api.txt`. You don't need them to decide.
