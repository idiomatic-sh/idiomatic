# domain/plan: Technical Requirements

## Plan crate directory structure

Target at the plan work order, with the existing source roles and the domain suite layout.

```text
idiomatic-sh-ryo-plan/
├── Cargo.toml
├── README.md
├── src/
│   ├── cases.rs
│   ├── expansion/
│   │   ├── concepts/
│   │   │   ├── arguments/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── arguments.rs
│   │   │   ├── filters/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── filters.rs
│   │   │   ├── join/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── join.rs
│   │   │   ├── operators/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── operators.rs
│   │   │   ├── pack/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── pack.rs
│   │   │   ├── parsers/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── parsers.rs
│   │   │   ├── relations/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── relations.rs
│   │   │   ├── state/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── state.rs
│   │   │   ├── statements/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── statements.rs
│   │   │   ├── text_ops/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   └── text_ops.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── expansion.rs
│   ├── kind_check/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   ├── kind_check.rs
│   ├── lib.rs
│   ├── lower/
│   │   ├── concepts/
│   │   │   ├── bases/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── bases.rs
│   │   │   ├── intern/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── intern.rs
│   │   │   ├── judge/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── judge.rs
│   │   │   ├── merge/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── merge.rs
│   │   │   ├── refusal/
│   │   │   │   ├── types.rs
│   │   │   │   └── types_test.rs
│   │   │   ├── refusal.rs
│   │   │   ├── split/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   └── split.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── errors.rs
│   │   ├── errors_test.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── lower.rs
│   ├── partition/
│   │   ├── concepts/
│   │   │   ├── anchors/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── anchors.rs
│   │   │   ├── classify/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── classify.rs
│   │   │   ├── columns/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── columns.rs
│   │   │   ├── crossings/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── crossings.rs
│   │   │   ├── demand/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── demand.rs
│   │   │   ├── filters/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── filters.rs
│   │   │   ├── locality/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── locality.rs
│   │   │   ├── origin/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── origin.rs
│   │   │   ├── subtree/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   └── subtree.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── partition.rs
│   ├── passes/
│   │   ├── concepts/
│   │   │   ├── axis_marks/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── axis_marks.rs
│   │   │   ├── expressions/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── expressions.rs
│   │   │   ├── reachability/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   ├── reachability.rs
│   │   │   ├── select_marks/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   └── select_marks.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── passes.rs
│   ├── typing/
│   │   ├── concepts/
│   │   │   ├── calls/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── calls.rs
│   │   │   ├── checks/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── checks.rs
│   │   │   ├── conditions/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── conditions.rs
│   │   │   ├── graph/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── graph.rs
│   │   │   ├── grouping/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── grouping.rs
│   │   │   ├── patterns/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── patterns.rs
│   │   │   ├── reshape/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── reshape.rs
│   │   │   ├── resolve/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── resolve.rs
│   │   │   ├── select/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   └── select.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── errors.rs
│   │   ├── errors_test.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   └── typing.rs
├── benches/
│   ├── performance.rs
│   ├── suites/
│   │   ├── expansion.rs
│   │   ├── kind_check.rs
│   │   ├── lower.rs
│   │   ├── partition.rs
│   │   ├── passes.rs
│   │   └── typing.rs
│   └── suites.rs
└── tests/
    ├── contracts.rs
    ├── fixtures/
    │   └── lower/
    │       ├── dagster/
    │       │   └── case.toml
    │       ├── django/
    │       │   └── case.toml
    │       ├── ruff/
    │       │   └── case.toml
    │       └── vscode/
    │           └── case.toml
    ├── suites/
    │   ├── contracts.rs
    │   └── instruments/
    │       ├── contract.rs
    │       └── contracts_suite.rs
    └── support/
        └── instruments/
            ├── fixtures.rs
            └── recorder.rs
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `expansion` | Steps stores plan steps and their metadata. | Read, expand or replace steps. |
| `lower` | RuleId carries the checked spelling and StepNodes holds bound slots. Keep the validation error in errors.rs. | Validate rule identifiers, implement their checked conversion and resolve bound nodes. |
| `partition` | PartitionedRule stores the cut and its planned slices. | Construct and inspect partitions. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


### Package suites and migration

Apply the following destination overrides when consuming [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv).
Carry the remaining source and role-local tests to their listed paths.

| Existing proof or source | Destination and owner |
|---|---|
| `tests/points.rs` in the move and test inventories | `tests/suites/instruments/contract.rs`, run by `tests/contracts.rs`. Preserve `plan_enters_every_point`: compare ordered entries, exits, counts and outcomes, including accepted zero-step and refused judgments and the mixed lower result. |
| Local point log | `tests/support/instruments/recorder.rs` observes the actual `LowerService`, `PassesService` and `PartitionService` point emissions. |
| Lowering, passes and cut growth checks in `benches/performance.rs` | Keep the Cargo entry point and N/4N comparisons. It dispatches replay cases from all six `benches/suites/` files. |
| Captured production boundaries | `tests/fixtures/lower/{django,dagster,vscode,ruff}/case.toml` pin the harness-enforced four-corpus matrix via `ryo_replay::Suite::run_corpus_matrix` and `verify-domain-suites.py` (use `crates/ryo/scripts/capture-corpus-fixtures.py` to generate and hash-verify manifests). Each corpus's checked capture contains the inputs, state and expected outputs for each service crossing in that build-139 (`2a207464ce`) load. |

The capture manifest lists all six consuming subjects and records each one's boundary inputs and answers.
Replay each service directly. Lower checks the resulting plans or located refusals. Expansion, typing and kind
checking restore their own inputs and check steps, typed columns and kind verdicts. Passes checks marked steps.
Partition checks the cut and slice. Compile cases for private services at their owner in the optimized library
test harness. Time only the actual invocation. Check recorded point names, row counts and outcomes on the
whole-program path under §9.

For the builder, `cargo test -p idiomatic-sh-ryo-plan --test contracts` must execute the named point
case. Run the package's ordinary unit tests and doctests as well. Select the component cases through
`cargo bench -p idiomatic-sh-ryo-plan --bench performance`. CI compares the required subjects and
case identities with actual passing runs and rejects an orphaned file, an ignored case or a digest mismatch.
The integrator retains the existing allocation gate on the whole workload. This crate has no specified
package-local allocation budget. See the [domain suite contract](../../PATTERN.md#domain-test-suites).

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.11 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.10 | the crate's build | open |

## 1. Purpose

`domain/plan` (package `idiomatic-sh-ryo-plan`, library `ryo_plan`) owns the plan: each pack's checked rule programs
lowered once and split into one plan per rule, with everything each rule's plan decides before the first file is read
(the passes' marks, the file and cross-file cut, the kind words it asks of the languages). It is its own crate because
the plan is one value computed once when rules load, and today it is spread over four places with no crate of its own:
the lowering and its passes in the query language (2,951 lines), the kind check beside it (197), the plan's types inside
`values` (about 125 lines of a 1,901-line module) and the executor's driver, late cut and kind refusal (806 lines,
the cut
with no tests), about 5,900 lines in all. The crate moves build 139's mechanisms behind one interface, `Lower`, without
redesigning them (mechanisms.md M9, M11).

## 2. Scope

| In | Out |
|---|---|
| lowering each compatible catalog group of a load once, and splitting it into one plan per rule (`Lower::lower`) | parsing RyoQL and its checks (domain/ryoql) |
| the typed checks that need an input's columns, run by `judge` and answered as ryoql's `CheckError`; a lint load runs none (section 10 row 9) | what an operator means, which inputs and columns it reads, its output shape (domain/operators) |
| the marking passes (semijoins, counts, axes with pushdown), injected as `Passes` | binding and freezing a request's programs for the workers (domain/programs) |
| each rule's cut (`RuleCut`, `Cut`, `Crossing`) and file slice (`RuleSlice`), injected as `Partition` | the admission flags that read the request and the languages (`file_cells`, `sliced_host`, `file_inventory`, `layout`: programs and project) |
| the kind check: each rule's first unknown kind word | knowing any language; kinds come in as `KindVocabularies` |
| merging a worker's rule plans into one program, equal steps one node, each base under its binding's alias (`Lower::logical`, `StepNodes`) | making the aliases and holding the merged program per call for each compatible load and target (domain/programs, application/execute) |
| one query's steps and headings, or why it cannot be planned (`Lower::judge`) | assembling the `query validate` report (inbound/validate) |
| `RuleId`, `PlanError`, the plan's value types and `PlanPoint` | interning the cut's keys (programs, through symbols) |

## 3. Definitions

| Term | Meaning |
|---|---|
| pack | the rules lowered together: a module catalog's queries, or observers with their ordinal producer outputs. |
| lower | turn checked rule programs into numbered, hash-consed operator steps (`OperatorCall`) and mark them. |
| plan | `Plan`: the relation names, one `PlannedRule` per planned rule and one `UnplannedRule` per refused rule. |
| split | a pack of several emitting rules gives each rule the steps its emit reaches, renumbered from 0; a pack of one keeps its whole plan. |
| merge | `logical`: append each selected binding's steps into one program, each base renamed to its binding's alias, so equal steps are one node. |
| `StepNodes` | the map from (binding, local step) to the merged program's node, build 139's `Bound.slots`. |
| cut | which steps of a rule run per file, which only in the cross-file phase, and what crosses between them (`RuleCut`). |
| crossing | one relation a cross-file reader reads: its columns, its key filters, its node bound, its subject scope (`Crossing`). |
| kind word | a word a rule compares against node kinds; unknown when no linked language names it. |
| typed refusal | a refusal that needs an input's columns (section 7), answered by `judge` as ryoql's located `CheckError` through `From<LocatedFault> for CheckError`, so validate and `query run` print the same bytes. |
| judge | the plan half of `query validate` and `query run`: lower one checked query and answer `JudgedQuery` or `PlanError`. |
| `Observed` | `RuleRole::Observed`: a rule lowered only because another rule observes it; never reported, left out of the marks. |
| the kit | the injected measuring adapter `I: instrumentation::Instruments`; `InstrumentsOff` in the product. |
| form B | PATTERN.md section 7: a service holding several other crates' services takes one environment trait (`LowerEnv`). |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, operators, ryoql, measure | rustc-hash =2.1.3, hashbrown =0.17.1, thiserror =2.0.20, regex-automata =0.4.18, regex-syntax =0.8.11 | domain/programs (`lower` at load, `logical` per rule at load and per call for each compatible load and target); inbound/validate and the SDK's `query run` (`judge`) | request |

symbols is imported because operators' `Compare::bind(Function, TextBytes)` takes `ryo_symbols::TextBytes`, the type the
kind check hands it before it asks `BoundComparison::holds` of each kind. tree is imported because `logical` builds each
`PlanInput::Tree(TreeInput)`, whose `columns` are `ryo_table::ColumnNumber`s, with `Catalog::tree_reading(relation)`
(build
139's `native_of`, finish.rs:603-611).

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_plan::lower::interface (src/lower/interface.rs)
/// The one plan interface: lower a load's packs, merge a worker's rule plans, judge one query.
/// Why one trait: `lower` and `judge` share the one lowering; `judge` adds the typed checks to it.
pub trait Lower: Send + Sync {
    /// Lowers each compatible catalog group of a load, into one plan per rule, with passes, kind check and cut.
    /// In: the load's packs, hosted relations, declared shapes and kinds. Out: `Plan`; a refused rule is in `unplanned`.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;
    /// Merges the given rules' plans into one program (equal steps one node), once per rule at load and per call for
    /// each compatible load and target.
    /// In: the plan and the worker's rules with their bases' aliases. Out: what `then` returns from the program and nodes.
    fn logical<T>(&self, plan: &Plan, rules: &[WorkerRule], then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T) -> T;
    /// Lowers one checked query with placeholder parameters, runs the typed checks and checks its kinds when given.
    /// In: the checked query and the kind vocabularies. Out: its steps and headings, or the `PlanError` that refuses it.
    fn judge(&self, query: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError>;
}
```

`logical` takes a continuation because a `LogicalProgram<'p>` borrows input lists that `Plan` does not own; the lists
are built in `logical`'s frame and programs calls operators' `prepare` inside `then`. Every caller holds the service as
a generic, so the generic method costs no `dyn`.

**What `lower` does** (build 139's `query_batch`, `query_parts` and `finish_plan`, lower.rs:90-249, and its admission's
cut, replay/batch.rs:149-204). Per catalog group: expansion (with `PlanLoweringError`'s refusals), the passes (with
`Observed` rules' emits left out of the marks, the retain at lower.rs:218), the split of each emitting rule's plan, the
kind check and the cut per rule. It runs none of the typed checks of section 7 (section 10 row 9): a rule with a typed
fault that lowers is planned and runs, as at build 139. The cut reads each step's output shape from
`OperatorCatalog::shape` (build 139's `exec.schema`, partition.rs:191). `lower` records each relation input in
`Plan.relations` (`PlanRelation`): a catalog relation by `Catalog::relation_named`, a relation a linked language
declares
(`indent-region` and `mention` among them, ledger L4) from `LowerRequest.declared`, a hosted relation by its position in
`LowerRequest.hosted`, an observation by its position in the consuming rule's `RuleContext.observations`.

Only catalog Nodes carry linked syntax kinds. Check equality, inequality and membership asks by exact word.
Bind GlobAny, Matches, StartsWith and EndsWith once per pattern ask and test the result against each kind.
An invalid pattern matches no kind. Preserve asked order within the rule and keep no matcher across rules.
`lower` asks these words even with empty vocabularies; judge skips them then.

**An observing rule's pack.** Lower observers with their batch and read each producer output by ordinal from that
lowering. Roll back a deferred
observer's tentative steps and retry it after recording the producers. Ignore failed producer outputs when a sibling
survives; no surviving output gives UnknownStep. Format unplanned lines in recording order with the query and
first-seen producer aliases. A single NotGiven retains the query wording.
The Emits rule receives UnplannedPack, the
observing rule aliased `query` and each producer `producer {i}` in first-seen order, printed "unplanned {alias}
{reason}"
and joined by "\n" (lower.rs:100, :211-216). When the one unplanned rule's reason is `NotGiven`, the answer is
`PlanError::Unplanned(NotGiven(..))`, printed "unplanned query no caller gives {name}" (lower.rs:211-213,
refusal.rs:41).

Programs calls `logical` per rule at load and once per call for each compatible load and target on the owner before
workers start.
Each WorkerRule identifies its load rule and its distinct binding. Iterate the selected rules' own steps, declaring
only reached inputs. Rewrite each given Base operand to PlanInput::Supplied at its call-wide alias address before
hash-consing. Declare that address with the base shape once. Execute reads the host table or layout part at that
address.
For an active BindingSlice::FileSlice take FileSlice.steps, otherwise take PlannedRule.scopes[step]. Merge equal
steps after remapping operands. Any per-file use makes the shared node per-file. Move StepNodes into the continuation
alongside the borrowed program. Programs retains it with the prepared result indexed by binding and local step.

Catalog::tree_reading identifies eligible Nodes, Edges, Places and TokenLinks. Project their native schema to the
reached base shape by column ordinal. Keep RelationInput for ordinary fill when the file supplies a reader override
or token order is unavailable for TokenLinks. Execute supplies PlanInputs::native_extent per file.
Places orders id,file,span,start-line,end-line,start-byte,end-byte,
start-column,end-column. TokenLinks orders source,target,link-kind,file,span in provider link order.
Declare hosted, observation and declared sources at their corresponding PlanInput addresses. For each crossing
declare its frontier place with its saved intermediate output shape. Call subject(node, crossing.subject) before
prepare. At load, resolve the written PlanEmit.subject in the emit step’s output shape and store the ordinal
in PlanEmit.subject_column. Keep the written subject for its existing readers. Both logical builds call
emit(dense_ordinal, mapped_node, emit.subject_column), including for emits with no crossing.

**What `judge` does** (build 139's `typecheck_kinds`, typecheck/use_case.rs:134-174, and `lowered_plan`, keeper.rs). It
lowers the checked query with placeholder parameters from `CheckedQuery.parameters` and runs the typed checks of
section 7 on that lowering, in the order section 7 gives. It answers the first of: `PlanError::Refused` (a typed
check), then the first plan failure (including `Admission`) or `MissingEmit` (the lowering), then `UnknownKind`
(use_case.rs:120-152).

A failed OperatorCatalog::shape at the admission schema request records UnplannedRule with PlanError::Admission,
preserving the OperatorFault, its shape and step/source context even with zero files. Programs retains other results
and maps this one to RuleRefusal::Plan. Lint validates only a refused rule to obtain its message (D3).
Judge resolves checked.named with every declared column kind including Span, takes kind attribution from root/linked
and retains the nested fragment trace and enclosing call span. Judge uses Description::vocabulary_of on the column;
for Closed(block), Terms::words_of and owner_of supply the ordered choices and owner. Use the projected column name
and article(column) for UnknownWord. Parse literal regexes only in judge, using regex-automata syntax and names_capture
over regex-syntax HIR. Record the first plan-only fault but continue independent typed checks. Return the first typed
refusal across statements before a saved planning failure, missing emit or unknown kind. Successful headings include
non-key projected columns in order even with zero rows.

A query with observations lowers each observation as a bound input typed by its declared columns, runs no kind check
(the kind check
is handed empty vocabularies when `query.observations` is not empty) and answers the historical typed count.
Count each typed step pushed, including hosted declarations and unreferenced steps. Propagate the deferred typed error
(use_case.rs:141-160; section 10 row 11). A typed refusal is always `CheckError::Located { origin, error: Type |
Invalid }`, built by `From<LocatedFault> for CheckError`, so validate and `query run` print the bytes they print today.

### 5.2 Ports (what the crate needs or implements)

```rust
// No port: the crate needs none. Its two injected seams are its own interfaces.
/// The marking passes (semijoins, counts, axes with pushdown), swappable so a test or an edge can replace them.
/// Crossed once per compatible catalog group per load.
pub trait Passes: Send + Sync {
    /// Marks one pack's expanded steps in place, as build 139's `mark_through` does. In: the steps. Out: nothing.
    fn mark(&self, steps: &mut Steps);
}
/// The cut, swappable so a test or an edge can replace it. Crossed once per rule per load.
pub trait Partition: Send + Sync {
    /// Decides one rule's cut and file slice from the facts `Steps` carries. In: the steps, the rule. Out: its cut.
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule;
}
/// One pack's expanded steps and the facts the cut reads; fields private, public so the two seams can name it.
pub struct Steps { /* private */ }
// src/expansion/service.rs
/// Lends typed calls in step order so a pass can inspect their payloads.
pub fn calls(steps: &Steps) -> &[OperatorCall];
/// Lends the current reader list for an input so the cut can follow its consumers.
pub fn readers(steps: &Steps, step: StepNumber) -> &[StepNumber];
/// Lends the admitted output shape so frontiers can retain computed columns.
pub fn shape(steps: &Steps, step: StepNumber) -> &Shape;
/// Reports emit use even for a step with readers so passes protect observable results.
pub fn emitted(steps: &Steps, step: StepNumber) -> Presence;
/// Lends this rule’s emit to classify its locality.
pub fn emit(steps: &Steps, rule: RuleOrdinal) -> &RuleEmit;
/// Lends direct base uses in operand order so partition can distinguish their provenance.
pub fn bases(steps: &Steps, step: StepNumber) -> &[BaseUse];
/// Installs a shape-preserving rewrite and updates both sides of the affected edges.
pub fn replace(steps: &mut Steps, step: StepNumber, call: OperatorCall, inputs: StepInputs);
/// One base operand and the facts used to determine its locality.
pub enum BaseUse {
    /// A built-in base, including the node extent for node tables.
    Catalog {
        /// Identifies the canonical catalog relation.
        relation: Relation,
        /// Distinguishes file from project scope.
        scope: RowScope,
        /// Retains the declared form and node extent for reach analysis.
        form: FactForm,
    },
    /// A supplied table and the column positions that carry file identities.
    Hosted {
        /// Identifies the supplied table within the host catalog.
        host: HostedNumber,
        /// Marks columns eligible for per-file slicing.
        file_columns: Box<[ColumnNumber]>,
    },
    /// Identifies the linked declaration whose shape supplied the input.
    Declared(RelationName),
    /// Identifies the input in the consuming rule’s observation context.
    Observation(ObservationBindingId),
}
/// One rule's `RuleCut` and `RuleSlice` as the cut answers them; fields private, read by `lower`.
pub struct PartitionedRule { /* private */ }
// src/partition/service.rs
/// Makes a cut's answer, so a cut written outside this crate can answer. In: the cut and the slice. Out: the value.
pub fn partitioned_rule(cut: RuleCut, slice: RuleSlice, scopes: Vec<StepScope>) -> PartitionedRule;
```

`Steps` carries everything build 139's cut reads (replay/batch.rs:150-204, partition.rs, demand.rs), so `cut` needs no
other argument and `PartitionService` holds no catalog: per rule, its split plan renumbered from 0 (`Cut.steps` indexes
it) with each step's output shape (`OperatorCatalog::shape`, build 139's `exec.schema`); each relation input's
`PlanRelation`, with the catalog's scope (`Catalog::scope_of`, build 139's `scope_of(r) == Project`) and, for a child
relation read in place, its extent (`FactForm::NodeTable`, build 139's `native_of`); which hosted relations hold `File`
cells (`HostedRelation.columns`, batch.rs:164-178); and the rule's emit. The extent in a `NodeDemand` is the catalog's;
the per-file reader applies `Catalog::effective_extent` with the language's expansions, as build 139's `extent_of` does
(finish.rs:595-601). The cut's helpers `origin` (demand.rs:191-298) and `native_child` (:485-495) are private functions
of `partition/service.rs`.

Group rules by compatible module catalog. PackRule.ordinal is assigned before grouping and refusal.
Read each consumer’s tables and observations from its own PackRule.context. Expand producers before their observers.
Resolve (original producer ordinal, written output) in the same lowering. Share equal output steps once.
As each successful plan is appended, insert its position in Plan.indices. Resolve each selected rule by one lookup.
For logical.emit and rule_demands use the binding’s dense index in attempted slice order, zero for a single rule.
Keep WorkerRule.rule as load identity and WorkerRule.binding as map key. The caller retains binding order.
Original catalog inputs carry canonical relation and Catalog::number_of slot on PlanInput::Catalog or TreeInput.
Read catalog.columns in its borrowed declaration order. Retain ordinary scopes for every step, including ProjectOnly.
Normalize crossing columns across the entire shape in ordinal order, dropping only explicit false mask bits.
emitted(step) includes emits with readers. emit(rule) lends its written emit. bases(step) lends direct base occurrences
in written operand order, including catalog scope and node extent, hosted file columns, declarations and observations.

Before marking, LowerService computes reader adjacency from its injected OperatorCatalog::inputs over each typed
call. Save written_inputs before ordering operands by field. Steps lends calls(), readers(step) and shape(step).
A pass reads Select's shared items through items() and its predicate through expression(); the kind walk and cut use
the same readers. replace(step,call,inputs) preserves the output shape and updates both ends of changed edges before
the next pass. A replacement pass and cut can therefore inspect the actual graph.

### 5.3 Factories (how an edge builds it)

```rust
/// The environment `LowerService` is built over (form B): the types of its eight collaborators.
pub trait LowerEnv: Send + Sync {
    /// Operators' comparisons, asked by the kind check (prefix, suffix, glob, regex).
    type Compare: ryo_operators::Compare + Send + Sync;
    /// Relations' catalog: a relation's name, scope, kinds, form and tree reading, read by `lower` and `logical`.
    type Catalog: ryo_relations::Catalog + Send + Sync;
    /// Describes the vocabulary attached to each catalog column for judge.
    type Description: ryo_relations::Description + Send + Sync;
    /// Supplies closed word lists and their diagnostic owners for judge.
    type Terms: ryo_relations::Terms + Send + Sync;
    /// Operators' catalog: a call's output shape from its inputs' shapes, so the cut needs no run.
    type Operators: ryo_operators::OperatorCatalog + Send + Sync;
    /// The marking passes; build 139's are `PassesService`.
    type Passes: Passes;
    /// The cut; build 139's is `PartitionService`.
    type Partition: Partition;
    /// The measuring adapter; `InstrumentsOff` in the product and gate images.
    type Instruments: instrumentation::Instruments;
}
impl<E: LowerEnv> LowerService<E> {
    /// Builds the plan service once, at an edge. In: the eight collaborators. Out: the service; never fails.
    pub fn new(compare: E::Compare, catalog: E::Catalog, description: E::Description, terms: E::Terms, operators: E::Operators, passes: E::Passes, partition: E::Partition, instruments: E::Instruments) -> Self;
}
impl<E: LowerEnv> Lower for LowerService<E> {}
impl<I: Instruments> PassesService<I> {
    /// Builds build 139's marking passes. In: the kit. Out: the passes, handed to `LowerService::new` as `E::Passes`.
    pub fn new(instruments: I) -> Self;
}
impl<I: Instruments> PartitionService<I> {
    /// Builds build 139's cut. In: the kit. Out: the cut, handed to `LowerService::new` as `E::Partition`.
    pub fn new(instruments: I) -> Self;
}
```

### 5.4 Key types

```rust
// src/lower/types.rs: what goes in
/// What one load hands `lower`.
pub struct LowerRequest<'a> {
    /// One batch per compatible catalog; each lowers once with its producers and observers.
    pub packs: &'a [PackPrograms],
    /// The caller's hosted relations; the cut reads which hold file cells.
    pub hosted: &'a [HostedRelation],
    /// The shape of every relation a linked language declares; typing and the cut read it.
    pub declared: &'a [DeclaredShape],
    /// The linked languages' kinds, for the kind check.
    pub kinds: &'a KindVocabularies,
}
/// One pack: the rules lowered together and what they share.
pub struct PackPrograms {
    /// The pack's rules, in ordinal order.
    pub rules: Vec<PackRule>,
    /// The parsed fragments the rules import.
    pub fragments: ParsedModules,
}
/// One rule of a pack.
pub struct PackRule {
    /// The rule's id, key of its parameters.
    pub rule: RuleId,
    /// The rule's root source, the frame expansion's `SourceFrame` starts from.
    pub source: QuerySourceId,
    /// The checked program ryoql made.
    pub program: RuleProgram,
    /// Whether the rule is reported or only observed.
    pub role: RuleRole,
    /// Original load position, retained across grouping and parse failures.
    pub ordinal: RuleOrdinal,
    /// Tables, observations and parameters belonging to this consuming rule.
    pub context: RuleContext,
}
/// Whether a rule is reported.
pub enum RuleRole {
    /// Reported; its emit counts in the marks.
    Emits,
    /// Lowered only because another rule observes it; never reported, left out of the marks.
    Observed,
}
/// The caller's values for one consuming rule.
pub struct RuleContext {
    /// Each rule's parameter values, by rule and parameter name.
    pub parameters: BTreeMap<RuleId, BTreeMap<ParameterName, PlanConstant>>,
    /// The caller tables the rules read.
    pub tables: Vec<ContextTable>,
    /// The observations the rules read.
    pub observations: Vec<ContextObservation>,
}
/// A caller table, load-time data.
pub struct ContextTable {
    /// The relation it fills.
    pub relation: RelationName,
    /// Its column names, in order.
    pub columns: Vec<ColumnName>,
    /// Its entries.
    pub entries: Vec<ContextEntry>,
}
/// One entry of a context table: its values in column order.
pub struct ContextEntry(
    /// The values.
    pub Vec<ContextValue>,
);
/// One value of a context entry, as text.
pub struct ContextValue { /* private */ }
/// An observation a rule reads.
pub struct ContextObservation {
    /// Its name.
    pub name: ObservationName,
    /// Its columns, in order; typing reads them as a bound input's columns.
    pub columns: Vec<ColumnName>,
    /// The rules producing it.
    pub producers: Vec<ObservationProducer>,
}
/// One producer of an observation.
pub struct ObservationProducer {
    /// The producing rule, by ordinal.
    pub rule: RuleOrdinal,
    /// The output it produces.
    pub output: ObservationName,
}
/// The shape of a relation a linked language declares.
pub struct DeclaredShape {
    /// The relation.
    pub name: RelationName,
    /// Its columns and kinds.
    pub shape: Shape,
}

// what comes out
/// What `lower` answers for one load.
pub struct Plan {
    /// Each relation input, its source and shape: input n reads `relations[n]`.
    pub relations: Vec<PlanRelation>,
    /// One plan per planned rule.
    pub rules: Vec<PlannedRule>,
    /// Every rule that could not be planned, with its reason.
    pub unplanned: Vec<UnplannedRule>,
    /// Original load ordinal to successful rule position, built while appending the rule.
    pub indices: HashMap<RuleOrdinal, Count>,
}
/// One relation input of the plan: what `logical` declares for it.
pub struct PlanRelation {
    /// The relation's name as the rules wrote it.
    pub name: RelationName,
    /// Where its rows come from.
    pub source: RelationSource,
    /// Its columns and kinds, declared with `LogicalProgram::input`.
    pub shape: Shape,
}
/// Where a relation input's rows come from.
pub enum RelationSource {
    /// A relation of the catalog; `Catalog::tree_reading` says whether it is read in place as the tree.
    Catalog(Relation),
    /// A relation a linked language declares (`LowerRequest.declared`).
    Declared,
    /// A caller's hosted relation, by its position in `LowerRequest.hosted`.
    Hosted(HostedNumber),
    /// An observation, by its position in the consuming rule's `RuleContext.observations`.
    Observation(ObservationBindingId),
}
/// One rule a worker binds, with the bases its binding gives (build 139's `Bound`, shared.rs:17-40).
pub struct WorkerRule {
    /// The rule.
    pub rule: RuleOrdinal,
    /// Each relation input its binding gives a table for, with that table's alias.
    pub given: Vec<GivenBase>,
    /// Identifies this binding in the call-wide map.
    pub binding: BindingNumber,
    /// Selects the scope contract of its actual layout.
    pub slice: BindingSlice,
}
/// One base a binding gives: `logical` keys a `Base` over `relation` by `alias` before merging.
pub struct GivenBase {
    /// The rule's relation input.
    pub relation: RelationInput,
    /// The call-wide alias of the table given for it: one per host table and one per layout part.
    pub alias: BaseAlias,
}
/// Identifies a supplied table or layout part in this call. Converts to and from u32.
pub struct BaseAlias(u32);
/// Identifies one bound instance of a load rule.
pub struct BindingNumber(pub Count);
/// Which contract sets scope for this binding.
pub enum BindingSlice {
    /// Use the ordinary cut.
    Ordinary,
    /// Use the active file layout.
    FileSlice,
}
/// One rule's own plan, decided before the first file.
pub struct PlannedRule {
    /// The rule, by ordinal across the load's packs.
    pub rule: RuleOrdinal,
    /// Its steps, numbered from 0: the steps its emit reaches, or the whole pack's plan for a pack of one.
    pub steps: Vec<OperatorCall>,
    /// Its findings step.
    pub emit: RuleEmit,
    /// Where it runs and what crosses.
    pub cut: RuleCut,
    /// Whether its held relations are read as each file's own rows.
    pub slice: RuleSlice,
    /// Ordinary locality for every original step, including project-only rules.
    pub scopes: Vec<StepScope>,
}
/// Whether a rule writes an emit.
pub enum RuleEmit {
    /// No emit; the caller refuses the rule with `PlanError::MissingEmit`.
    Unwritten,
    /// The emit it writes.
    Written(PlanEmit),
}
/// A rule's findings step.
pub struct PlanEmit {
    /// The step that emits.
    pub step: StepNumber,
    /// The subject it names.
    pub subject: EmitSubject,
    /// Its key columns.
    pub key: Vec<ColumnName>,
    /// The subject's position in the emit step's output shape, retained at load for both logical builds.
    pub subject_column: ColumnNumber,
}
/// A rule `lower` could not plan.
pub struct UnplannedRule {
    /// The rule, by ordinal.
    pub rule: RuleOrdinal,
    /// Why; its text equals build 139's.
    pub reason: PlanError,
}
/// An observing rule's pack refusal: one line per unplanned rule of its pack, in recording order.
pub struct UnplannedPack {
    /// The lines.
    pub lines: Vec<UnplannedLine>,
}
/// One unplanned rule of an observing rule's pack. Display: "unplanned {alias} {reason}".
pub struct UnplannedLine {
    /// Its alias in the pack: `query` for the observing rule, `producer {i}` for a producer.
    pub alias: PackAlias,
    /// Why the lowering refused it.
    pub reason: PlanLoweringError,
}
/// A rule's alias in its pack's refusal text (lower.rs:100).
pub struct PackAlias { /* private */ }
/// What `judge` answers for one query.
pub struct JudgedQuery {
    /// Typed checked steps with observations, otherwise runnable lowered steps.
    pub steps: StepCount,
    /// The emit step's typed columns, in order.
    pub headings: Vec<ColumnName>,
}
/// The map from (binding, local step) to the merged program's node; fields private.
pub struct StepNodes { /* private */ }
// src/lower/service.rs
/// Takes each binding’s node IDs in local-step order for the logical continuation.
pub fn step_nodes(bindings: BTreeMap<BindingNumber, Vec<PlanNodeId>>) -> StepNodes;
/// Answers the node a rule's step became in the merged program. In: the binding and local step. Out: the node.
pub fn node(step_nodes: &StepNodes, binding: BindingNumber, step: StepNumber) -> PlanNodeId;

// src/partition/types.rs: each rule's cut, decided at load
/// Where a rule runs.
pub enum RuleCut {
    /// Only within each file; the rule never enters the cross-file phase.
    FileLocal,
    /// Only in the cross-file phase: every base is project-held, hosted or the file relation.
    ProjectOnly,
    /// Within each file and again across files, with what crosses.
    Split(Cut),
}
/// A split rule's cut.
pub struct Cut {
    /// Each step's scope, indexed by step number.
    pub steps: Vec<StepScope>,
    /// What crosses between files, sorted by step (a lookup is a binary search); the hand-over key's input order:
    /// execute's `CutFrontier::Rows.inputs[i]` and operators' `FrontierPlace.input` i both name `crossing[i]`.
    pub crossing: Vec<Crossing>,
    /// The emit's scope.
    pub emit: StepScope,
}
/// One relation a cross-file reader reads.
pub struct Crossing {
    /// The step whose output crosses.
    pub step: StepNumber,
    /// The columns cross-file readers read.
    pub columns: ColumnSet,
    /// The literal equalities one of which a crossing row must satisfy.
    pub keys: Vec<CrossingKey>,
    /// Which rows can be needed.
    pub bound: CrossingBound,
    /// The file-subject column, read by operators' `PreparedProgram::subject_scope`.
    pub subject: SubjectScope,
    /// Intermediate output schema retained at admission for frontier declaration.
    pub shape: Shape,
}
/// Which rows of a crossing can be needed; at most one bound holds per input.
pub enum CrossingBound {
    /// No bound proved: every row crosses.
    All,
    /// Rows keyed by a column, within the nodes it can need.
    KeyedBy {
        /// The input column carrying the key.
        column: ColumnNumber,
        /// The nodes it can need.
        nodes: NodeDemand,
    },
    /// Rows at nodes reachable from the demand.
    Reachable(NodeDemand),
    /// Rows below an ancestor axis's domain step.
    BelowAncestorDomain(StepNumber),
}
/// The nodes a crossing can need, numbered by plan steps.
pub enum NodeDemand {
    /// The nodes a step's column holds, narrowed by key tests.
    Column {
        /// The step.
        step: StepNumber,
        /// Its column.
        column: ColumnNumber,
        /// The literal tests on it.
        keys: Vec<CrossingKey>,
    },
    /// The children of the demanded nodes, within an extent.
    Children(Box<NodeDemand>, NodeExtent),
    /// The nodes below the demanded nodes, within an extent.
    Below(Box<NodeDemand>, NodeExtent),
    /// The nodes above the demanded nodes, within an extent.
    Above(Box<NodeDemand>, NodeExtent),
    /// Any of several demands.
    Union(Vec<NodeDemand>),
}
/// One literal equality a crossing row must satisfy.
pub struct CrossingKey {
    /// The column tested.
    pub column: ColumnNumber,
    /// The key's bytes.
    pub text: KeyBytes,
}
/// A crossing key's bytes; programs interns them once at load.
pub struct KeyBytes { /* private */ }
/// Whether a rule's held relations can be read as each file's own rows.
pub enum RuleSlice {
    /// They can, with the slice.
    Sliced(FileSlice),
    /// They cannot.
    Unsliced,
}
/// The relations read as each file's own rows and the steps that are then per file.
pub struct FileSlice {
    /// The project-held relations read per file.
    pub relations: Vec<Relation>,
    /// Each step's scope under the slice.
    pub steps: Vec<StepScope>,
}

// src/lower/errors.rs: PlanError; src/lower/types.rs: UnknownKind, PlanLoweringError, WrittenText, EmitSubject,
// PlanPoint; src/lower/errors.rs: RuleIdSchemaError; src/lower/concepts/refusal/types.rs: refusal payloads
/// Why a rule or a query cannot be planned; each message equals build 139's. Clone, Debug and Display.
pub enum PlanError {
    /// Schema lookup failed at admission, preserving the operator diagnostic.
    Admission {
        /// Identifies the step whose shape lookup failed.
        step: StepNumber,
        /// Retains the innermost fragment source and enclosing trace.
        origin: Attribution,
        /// Preserves the offending written span through split.
        span: QuerySpan,
        /// Keeps the original operator refusal and shape.
        fault: OperatorFault,
    },
    /// The rule writes no emit ("missing query emit").
    MissingEmit,
    /// A kind word no linked language names.
    UnknownKind(UnknownKind),
    /// The lowering refused the rule ("unplanned query {reason}").
    Unplanned(PlanLoweringError),
    /// A typed check refused it, as ryoql's located `CheckError` (`judge` only); Display is the `RefusedQuery`'s.
    Refused(CheckError),
    /// A rule of an observing rule's pack was refused; Display: its lines joined by "\n".
    UnplannedPack(UnplannedPack),
}
/// A kind word no linked language names. Display: "kind `{word}` names no kind of {languages}". Clone, Debug.
pub struct UnknownKind {
    /// The word.
    pub word: KindWord,
    /// The languages asked.
    pub languages: Vec<LanguageName>,
}
/// Why the lowering refused a rule; texts verbatim. Clone, Debug.
pub enum PlanLoweringError {
    /// A parameter no caller gives.
    NotGiven(WrittenText),
    /// An operator argument the operator does not take.
    OperatorArgument {
        /// The operator.
        operator: WrittenText,
        /// The argument.
        argument: WrittenText,
    },
    /// A relation argument that names no relation.
    RelationArgument(WrittenText),
    /// A fragment no module gives.
    UnknownFragment(WrittenText),
    /// A parameter the rule does not declare.
    UnknownParameter(WrittenText),
    /// A step name no step has.
    UnknownStep(WrittenText),
    /// A column with no name.
    UnnamedColumn,
    /// A rule whose text did not read ("query not read: {0}").
    Unread(WrittenText),
}
/// Text as the rule wrote it, quoted in a refusal.
pub struct WrittenText { /* private */ }
/// The subject an emit names.
pub struct EmitSubject { /* private */ }
/// A rule's id: made by `TryFrom<WrittenText>` (refusing blank text), shown through `Display`; fields private.
pub struct RuleId { /* private */ }
/// Why a rule id is refused. Implements Display and std::error::Error for propagation.
pub enum RuleIdSchemaError {
    /// The text was blank ("a rule id is not blank").
    Blank,
}
/// The crate's measuring points; `From<PlanPoint> for PointName` gives each its stable name.
pub(crate) enum PlanPoint {
    /// `plan.lower`: one load.
    Lower,
    /// `plan.lower.pack`: one compatible catalog group.
    LowerPack,
    /// `plan.expansion`: numbered, hash-consed steps.
    Expansion,
    /// `plan.typing`: each step's typed columns.
    Typing,
    /// `plan.passes.uses`: who reads which column, before the passes.
    PassUses,
    /// `plan.passes.semijoins`.
    PassSemijoins,
    /// `plan.passes.counts`.
    PassCounts,
    /// `plan.passes.axes`.
    PassAxes,
    /// `plan.partition`: one rule's cut.
    Partition,
    /// `plan.kind_check`: each rule's first unknown kind word.
    KindCheck,
    /// `plan.logical`: one worker's merge.
    Logical,
    /// `plan.judge`: one query.
    Judge,
}
```

Types named from other crates, never redefined here: operators' `OperatorCall`, `StepNumber`, `StepScope`, `ColumnSet`,
`StepCount`, `PlanConstant`, `LogicalProgram`, `Compare`, `OperatorCatalog`, `RuleOrdinal`, `SubjectScope`,
`ParameterName`, `PlanNodeId`, `RelationInput`, `HostedNumber`, `ObservationBindingId`; ryoql's `CheckedQuery`,
`CheckError`, `QuerySourceId`, `RuleProgram`, `ParsedModules`,
`ObservationName`; table's `ColumnName`, `ColumnNumber`, `Shape`; relations' `Catalog`, `HostedRelation`, `Relation`,
`RelationName`, `NodeExtent`, `KindVocabularies`, `KindWord`, `LanguageName`. Numbering promised on `Plan`: relation
input n reads `Plan.relations[n]`; a rule's step n is `lower::service::node(binding, n)` in the program `logical` wrote.
`PlanError`, `PlanLoweringError`, `UnknownKind`, `UnplannedPack` and `UnplannedLine` are `Clone` and `Debug`
(`Programs` keeps the load's refusals, ledger L27); `PlanError`'s Display is the text this section gives each variant.

Lower moves the completed binding-to-node map into lower::service::step_nodes before invoking the continuation.
Private tests beside each service exercise plan’s own implementation with local mocks of its imported traits.

- LowerService returns the planned rule, the mapped node through the continuation, and the judged headings and count.
- PassesService preserves the written emit, output shape and reader links when the emitted producer has a reader.
- PartitionService returns FileLocal and PerFile for a file-local catalog base, ProjectOnly and CrossFile for a held
  project base, and Unsliced for both one-step inputs.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PLAN-1 | `lower` MUST take every pack of a load in one call and lower each compatible catalog group once, giving each rule its own plan; only `logical` MUST merge rule plans, so equal steps of a worker's rules are one node. | tests `split_per_query`, `lower_once_per_catalog_group` |
| REQ-PLAN-2 | Each admitted rule's cut (`FileLocal`, `ProjectOnly` or `Split(Cut)`, and what crosses) MUST be in the plan when `lower` returns; nothing about it MUST be worked out per worker, file or row. | tests `rule_cut_three_cases`, `cut_contract` |
| REQ-PLAN-3 | A rule the crate cannot plan MUST land in `Plan.unplanned` with a typed `PlanError` whose message equals build 139's byte for byte, an unknown kind word included. | tests `domain::kind_check::service_test::succeeds` (20 rows), `observing_pack_refusal` |
| REQ-PLAN-4 | `lower` and `judge` MUST share the one lowering; `judge` MUST add the typed checks of section 7 to it and `lower` MUST run none of them, so a rule with a typed fault that lowers is planned; the crate MUST NOT keep a second lowering. | tests `lower_and_judge_refuse_alike`, typecheck's 3 success rows, oracle regenerated |
| REQ-PLAN-5 | Relation input n MUST be `Plan.relations[n]`, and a rule's step n MUST be node `lower::service::node(binding, n)` of the program `logical` wrote. | test `step_numbers_map_to_nodes` |
| REQ-PLAN-6 | No public signature MUST name storage: the plan speaks of steps, columns and keys, never rows, cells or table layout. | listing check "the plan names no storage" |
| REQ-PLAN-7 | The `Emits` rule of an observing rule's pack with an unplanned rule MUST be unplanned with build 139's joined text, one "unplanned {alias} {reason}" line per unplanned rule in recording order, producers aliased `producer {i}`. | test `observing_pack_refusal` |
| REQ-PLAN-8 | `judge` MUST answer the first of `Refused`, then the first plan failure (including `Admission`) or `MissingEmit`, then `UnknownKind`; for a query with observations it MUST run no kind check. | tests `judge_order`, `judge_with_observations` |
| REQ-PLAN-9 | `logical` MUST key each step by the step alone after renaming each given base to its alias, so equal steps of the worker's rules are one node and bases given different tables stay apart. | tests `logical_merges_equal_steps`, `given_bases_merge_by_alias` |
| REQ-PLAN-10 | Lower MUST preserve original ordinals and observer-local contexts within a compatible batch, reuse producer outputs once and partition each split rule from retained shapes without an evaluator. | batch_producers and the section 8 upgrade cells |

## 7. Behaviour

```gherkin
Feature: lower a load

  Scenario: a pack of several emitting rules is split per rule
    Given one pack whose two emitting rules share a step
    When lower is called with that pack
    Then each PlannedRule holds only the steps its emit reaches, renumbered from 0 in step order
    And no step is shared across incompatible catalog groups

  Scenario: a pack of one emitting rule keeps its whole plan
    Given a pack with one emitting rule and its observed producers
    When lower is called
    Then that rule's PlannedRule.steps is the pack's whole plan
    And the observed producers' emits are left out of the marks, as build 139's retain does

  Scenario: a rule the lowering refuses
    Given a rule that names a step no fragment gives
    When lower is called
    Then the rule is in Plan.unplanned with PlanError::Unplanned(PlanLoweringError::UnknownStep(..))
    And the message text equals build 139's

  Scenario: an unknown kind word
    Given a rule comparing a kind word that no language in kinds names
    When lower is called
    Then the rule is in Plan.unplanned with PlanError::UnknownKind
    And its Display is "kind `{word}` names no kind of {languages}"

  Scenario: a typed refusal independent of admission
    Given a rule with a negated where condition whose admission schema succeeds
    When lower is called
    Then the rule has its PlannedRule and runs, as at build 139
    And judge on the same query answers PlanError::Refused(CheckError::Located { .. })

  Scenario: deferred observer with no surviving producer
    Given a deferred observer whose only producer fails
    When lower retries the observer after recording the producer
    Then its UnplannedPack prints the producer refusal then the query UnknownStep separated by a newline

Feature: decide the cut at load

  Scenario Outline: the three cuts
    Given a rule whose bases are <bases>
    When lower is called
    Then its PlannedRule.cut is <cut>

    Examples:
      | bases                                                   | cut          |
      | all project-held, hosted or the file relation            | ProjectOnly  |
      | read only within one file                                | FileLocal    |
      | read within each file and again across files             | Split(Cut)   |

  Scenario: a planted bug the cut test must catch
    Given a step marked file-local that reads a cross-file input
    When the cut contract test runs
    Then it fails

Feature: merge the selected bindings

  Scenario: equal steps of two rules are one node
    Given two planned rules whose plans hold an equal step
    When logical is called with both rules
    Then the program has one node for that step
    And StepNodes maps each binding and local step to that node
    And the node runs per file when either rule runs that step per file

  Scenario: bases given different tables stay apart
    Given two planned rules with an equal Base step whose bindings give it different aliases
    When logical is called with both rules
    Then the program has two nodes for that step
    And each reads the rows from its own supplied table

Feature: judge one query

  Scenario: a valid query
    Given a checked query that lowers to 3 steps
    When judge is called
    Then the answer is JudgedQuery { steps: 3, headings: the emit step's typed columns in order }

  Scenario: the lowering refuses the query
    Given a checked query the lowering refuses
    When judge is called
    Then the answer is PlanError::Unplanned or PlanError::MissingEmit

  Scenario: no language linked
    Given empty kind vocabularies
    When judge is called
    Then no kind word is checked

  Scenario: a query with observations
    Given a checked query that reads an observation and names a kind word no linked language names
    When judge is called
    Then the answer is JudgedQuery with the typed checked step count
    And no kind word is checked

  Scenario: a typed fault and an unknown kind word
    Given a checked query with a typed fault that also names an unknown kind word
    When judge is called
    Then the answer is PlanError::Refused
```

**The refusal table: the typed refusals `judge` makes.** ryoql's older lowering (`Q` =
`crates/ryo/crates/query_language/src/domain` at build 139) makes 32 refusals plus the `Located` wrapper at 69 sites in
12 files; `BadArgument` has 25 reasons (`ArgumentFault`, lowering/errors.rs:246-277) set at 38 sites and built by one fn
(resolving/service.rs:271). The older lowering is deleted (ryoql decision 1) and plan preserves the texts of the
refusals it owns. The three F rows
belong to ryoql and never reach judge. The historical refusals reach `CheckError` as `Type` (KindMismatch,
OrderNotNumber, UnknownWord, NotText),
`UnknownRelation` (UnknownRelation) or `Invalid` (the rest), wrapped in `Located`. Place codes: **call** the written
`Call.span`; **stmt** the `LetStep.span` (the emit's span at the emit); **cond** the comparison's span; **fn** the
applied function's span; **origin** the `Located` wrapper's `QueryOrigin` (source, statement span, import and call
trace). Decided at: **G** expansion's argument reading (`given`, `operators`, `filters`); **T** `typing`; **X**
expansion (`inlined`, `rule_emit`); **F** ryoql's front (stays in `check`); **D** no refusal in the one lowering.

| # | Variant | Sites (file:line under Q) | Message | Place | At |
|---|---|---|---|---|---|
| 1 | SemanticArgument | rendering:40 | semantic call has an extra or repeated argument `{name}` | call | G |
| 2 | CrossFileSemantic | rendering:54 | semantic call requires per-file input | call | T (locality) |
| 3 | InvalidSemanticLiteral | rendering:90,142,157,160,163,166 | semantic call has an invalid context or width | call | G |
| 4 | SpanBoundsArgument | spanning:116 | span-bounds has an extra or repeated argument `{name}` | call | G |
| 5 | SourceMatchesArgument | substituting:52 | source-matches has an extra or repeated argument `{name}` | call | G |
| 6 | CrossFileSourceMatches | substituting:65 | source-matches requires per-file input | call | T (locality) |
| 7 | SourceMatchesLinePair | substituting:86 | source-matches requires both `base-line` and `line-output`, or neither | call | G |
| 8 | SourceMatchesCapturePair | substituting:119 | source-matches requires `capture` with `capture-output`, and capture-line-output requires `base-line` | call | G |
| 9 | SourceMatchesCaptureMissing | substituting:167 | source-matches regex has no named capture `{name}` | call | T (judge-only capture validation) |
| 10 | SpanArgument | spanning:43 | span-between has an extra or repeated argument `{name}` | call | G |
| 11 | CrossFileSpan | spanning:56 | span-between requires per-file input | call | T (locality) |
| 12 | CrossFileSpanKey | refusing:86 | a step keyed on spans alone needs per-file input; key it by `file` or a node as well | stmt | T (locality) |
| 13 | MixedVertices | refusing:123 | a closure, follow or cycles step needs a source and a destination of one kind | stmt | T |
| 14 | TooManyComparisonOrigins | comparing:332 | too many comparison source origins | cond | D (the u32 overflow of a table only the older lowering has) |
| 15 | Located (wrapper) | assembling:161 | `{error}` | origin | X (the source frame) |
| 16 | FragmentContract | assembling:188,200,212,238,255,263 | `{message}` (input did not link; not a relation source; unknown relation cell type; expected column `a` of type `t`, found `b` of type `{:?}`; expected n columns, found m; the returned step was not produced) | origin: the input span, else the fragment's `output_span` | X (`inlined`: inputs before its lets, output after) |
| 17 | DuplicateOutput | calling:130,151,173,359 rendering:94 reshaping:252 spanning:75,138,145 substituting:151,262 traversing:136,216 | output column `{name}` already exists | call | T |
| 18 | InvalidRegex | comparing:303 substituting:159,269 | invalid regular expression: {reason} | cond / call | T (judge-only literal parsing) |
| 19 | UnknownRelation | resolving:169,206 | no relation named `{name}` | source span | F (ryoql's front decides first; :169 is a u32 overflow) |
| 20 | UnknownStep | resolving:141 | no step named `{name}` above this line | stmt | F (ryoql's front first; `PlanLoweringError::UnknownStep` stays the guard) |
| 21 | UnknownColumn | resolving:32 comparing:198 | no column named `{name}` here | stmt; the emit's subject and key under the emit origin | T; X (`rule_emit`) |
| 22 | ComputedColumn | joining:76 selecting:69 | a select here keeps only the columns it reads, not one computed by a function | stmt | D (decision 7) |
| 23 | NegatedCondition | selecting:261 | a where here tests conditions as written, not a negated one | stmt | T (judge only) |
| 24 | UnknownSide | joining:150 | no side of the join is named `{alias}`; the join reads {sides} | stmt | T |
| 25 | UnknownSideColumn | joining:199 | the side `{alias}` of the join has no column named `{name}` | stmt | T |
| 26 | UnknownParameterType | assembling:47 | no parameter type `{name}` | `ParameterDeclaration.span`, never wrapped | F (ryoql resolves `CheckedQuery.parameters`) |
| 27 | KindMismatch | calling:370,395 comparing:293 rendering:84,154 spanning:71,132 substituting:73,95,256 | cannot compare these two sides | call / cond | T |
| 28 | OrderNotNumber | resolving:369 | `{operator}` orders by a number, and its order column `{column}` is not one | call | T |
| 29 | WrittenRowWidth | reshaping:282 | row {row} of `rows` has {found} cells, and `columns` names {expected} | call | G |
| 30 | NotText | comparing:158,283 | `{function}` takes text, and its argument {n} is not text | fn / cond | T |
| 31 | FunctionArity | comparing:148 | `{function}` takes {takes} | fn | G (`filters::function`) |
| 32 | UnknownWord | comparing:364 | `{word}` is not {article(column)} {column} of {owner}; the {column}s are {words} | cond | T (closed words ride on the typed column) |
| 33 | BadArgument | resolving:276; reasons set at calling:61,64,224,251,270,283,384,435 combining:34,61,139 iterating:59,66,82,104 joining:300,311,322,336,344 reshaping:171,178,188,195,275,320,328,341 resolving:256,293,313,326,342 traversing:43,55,273,280,302 | `{operation}` cannot use its argument `{argument}`: {reason} | call | G; T for the 7 reasons that read input kinds (SameColumns, MatchingGraphEntities, MatchingGraphKeys, NumericGraphOrder, MatchingStates, ExpectedTextColumn, SiblingOverTree) |

Totals: G 12 (and 18 of `BadArgument`'s reasons), T 14 (and 7 reasons), X 2, F 3, D 2. A type mismatch in a comparison
(text "a" against number 1) is `KindMismatch`, a `Type` refusal (typecheck use_case_test.rs:136-149, :320-329).

**Order.** Per statement: fragment input contracts, then the call's or select's reading and typing, then spans-alone
and mixed vertices, then the step is built; a fragment's output contract after its lets; the emit last. This is the
older lowering's order (assembling.rs:90-135) inside plan's statement-order walk (plan_lowering/expansion/service.rs:
148-158, 384-425). A plan-only refusal of a statement (`OperatorArgument`, `UnnamedColumn`, ...) comes after that
statement's typed checks.

**Answers that change**, each named, all on the `judge` path (ryoql decision 1 deletes the older lowering; decision 7
types computed columns): (1) up to 694 mutant oracle rows, plus 13 plan rows, that the older checks stopped at a
computed
column are refused where today the plan accepted them or refused at byte 0; (2) `query run` of a select keeping a
computed column: refused today, runs.
Judge preserves NegatedCondition and typed refusal priority across independent statements.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 1: one front end; the cut indexes closed readers once (start-up 341.3 -> 317.9 ms) | `partition/service.rs`, per rule over its own plan, inside `lower` | `Lower::lower` takes every pack in one call; `PlannedRule.steps`; `Partition::cut` |
| row 7: file-local rules leave the cross-file phase (dagster 26.127 -> 22.124 CPU-s, 1,245.4 -> 477.0 MiB) | `partition/` | `PlannedRule.cut` (`FileLocal`, `ProjectOnly`, `Split(Cut)`); `Crossing.columns`, `keys` |
| row 8: each pack lowered once, each rule its renumbered subset (888 -> 586 M instructions) | `lower/service.rs`, `partition/service.rs` | `lower(LowerRequest { packs, .. })` once per load; `PlannedRule.steps` |
| row 16: the scalar test pushed through an inner join into the scan (23.887 -> 23.267) | `passes/service.rs` (the axes stage) | `Passes::mark`; operators' `SelectArguments` |
| row 20: one shared plan per reader (64.064 -> 52.952 CPU-s) | `lower/service.rs` (`logical`) | `Lower::logical(plan, rules, then)` keyed by the step alone, `WorkerRule.given`, `StepNodes` |
| row 23: closed capture by subject (project 29.306 -> 3.565) | `partition/types.rs` | `Crossing.subject: ryo_operators::SubjectScope` |
| row 35: step summaries decide pairs (django 11.60 -> 9.10) | `lower/step_nodes/` | node identity of the merged program, so operators' `StepSummary` is shared per node |
| row 40: in-process lowering (8.0 -> 0.093 CPU-s) | `lower/` | no encoded or precompiled pack in any signature |
| literal rows, predicates and projections interned (no figure recorded) | `lower/service.rs` (`SharedPlanData`) | one `Arc` per equal literal across the load |

Lost and not carried: row 27 (rules anchored at a node, 17 to 43 times worse) and row 46 (the separate engine crate).
Upgrade 2 measures fastapi lowering/admission against 544,088,380 Ir and zero-file expansion::lets against
272,001 calls. Record residual SharedSteps::append calls from the retained split. Upgrade 3 measures zero-file
start-up against 700,471,502 Ir. Python start-up on four benches and one-worker CPU must improve beyond noise;
hold TypeScript and Rust start-up and the Tastemaker check gain. Price each load and target, including unclaimed.
Record the 64 ms observer and 19 ms empty-epoch removals, the remaining part of 103 ms typing, and the
71.9–74.1 ms pack target separately. Keep the prepared plan for each split rule for cross-file work.

| Mechanism it must not change | Why |
|---|---|
| Pack split and binding merge | upgrades.md section 2 keeps per-rule plans; merge once per call for each compatible load and target |
| Observation lowering | read producer outputs by ordinal from the same batch |
| Admission | upgrades.md section 3 uses lowered shapes for the cut once at load |
| a lint load only lowers; the typed checks run in `judge`, which lint asks only for a rule lowering refused (section 10 row 9) | build 139's start-up: the lint path runs no typed check |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_plan` (fastapi, dagster, hono, ripgrep, root) | measured beside the new tree | +0.2% or less where the crate is at least 1% of the total |
| G1 program total | measured beside the new tree | +0.2% or less |
| G3 allocator calls | measured beside the new tree | +0.5% or less |
| G2 peak heap, dagster and fastapi (row 7) | 419.3 MiB, 240.0 MiB | no worse beyond the noise floor (0.00%) |
| start-up and one-worker CPU cells | gate-outcome.md | Python improves beyond its noise floor; TypeScript and Rust start-up hold |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `LowerService::<E>::new` | `E::Compare: ryo_operators::Compare`, `E::Catalog: ryo_relations::Catalog`, `E::Description: Description`, `E::Terms: Terms`, `E::Operators: ryo_operators::OperatorCatalog`, `E::Passes: Passes`, `E::Partition: Partition`, `E::Instruments: Instruments` | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`); handed to programs and validate |
| `PassesService::new` | `I: Instruments` | the same edges, passed in as `E::Passes` |
| `PartitionService::new` | `I: Instruments` | the same edges, passed in as `E::Partition` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a `PassesService` or `PartitionService` inside `LowerService` | `E::Passes`, `E::Partition` through `new` |
| a comparison, a relation catalog, an operator catalog, another crate's service (no matcher of its own) | `E::Compare`, `E::Catalog`, `E::Description`, `E::Terms`, `E::Operators` |
| a run or step evaluation to compute the cut | `OperatorCatalog::shape`, a pure read |
| a store, scheduler, cache, clock, allocator counter, span, global or singleton | the kit through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| none in this code at build 139 (no environment read, no feature in the lowering, the cut or the kind check) | not needed |
| the capture separator, an optional text threaded through the executor's lowering | the constant "/" in `lower/constants.rs` |
| Cargo features | none |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `plan.lower` (`Lower`) | `Lower::lower` | yes: rules in the packs / planned rules |
| `plan.lower.pack` (`LowerPack`) | one compatible catalog group | yes: rules of the pack / steps |
| `plan.expansion` (`Expansion`) | numbered, hash-consed steps | yes: out: steps |
| `plan.typing` (`Typing`) | each step's typed columns | yes: in: steps typed |
| `plan.passes.uses` (`PassUses`) | `PassesService`, before the passes | no |
| `plan.passes.semijoins` (`PassSemijoins`) | `PassesService` | yes: out: steps marked |
| `plan.passes.counts` (`PassCounts`) | `PassesService` | yes: out: steps marked |
| `plan.passes.axes` (`PassAxes`) | `PassesService` | yes: out: steps marked |
| `plan.partition` (`Partition`) | `PartitionService`, one rule's cut | yes: the rule's steps / crossings |
| `plan.kind_check` (`KindCheck`) | each rule's first unknown kind word | no |
| `plan.logical` (`Logical`) | `Lower::logical` | yes: rules / nodes |
| `plan.judge` (`Judge`) | `Lower::judge` | typed count in JudgedQuery; accepted/refused outcome |

In lower/types.rs define `const ACCEPTED: OutcomeName = instrumentation::outcome_literal(b"accepted")` and
`const REFUSED: OutcomeName = instrumentation::outcome_literal(b"refused")`. Call Instruments::outcome once at Judge per
judgment and once at Lower per emitting rule’s final decision, including accepted zero-step judgments.
Record step quantities separately from these counts.

Places with deliberately no point (per element; measured out of process by crate): step numbering (hash-consing one
step); a column's use, asked per step and column; one word against the vocabularies; one step appended to the merged
program. P38 covers plan. Benchmarks owns the per-rule compile and case times in bench-verify.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where the file and cross-file cut is decided | The plan decides it when rules load (`PlannedRule.cut`), with operators' `OperatorCatalog::shape` giving a step's output columns without running it | Accepted | rows 7 and 1 (the largest memory gain on record, dagster 1,245 -> 477 MiB) are the cut; it is a static fact of the plan and has no test today |
| 2 | Who owns the step type, and the plan's name | Operators own `OperatorCall` and its arguments; plan owns `Plan`, `PlannedRule`, `Cut`, and reads a written call's arguments itself, in expansion with their refusals | Accepted | one definition per operator; `FinishPlan` becomes `Plan` |
| 3 | Validate's plan half, and who builds the report | `judge` answers only steps, headings or the refusal; inbound/validate assembles the `query validate` report; the kind vocabularies live in relations | Accepted | relations read and operators used are ryoql's facts; the unknown word's place is ryoql's `locate` |
| 4 | Plan shape downstream | Split per rule at load; one per-rule graph at load and one merged graph per call for each compatible load and target | Settled | upgrades.md section 2, owner D7 |
| 5 | Which old proof to restate | Main's 20 kind-check rows and 8 cut rows restated against `lower`, `judge` and `Cut`, plus a new cut contract test; main's optimizer tests recorded as not carried | Accepted | the cut has no tests at build 139; the kind refusal's 5 tests at build 139 (executor check_session/kinds_test.rs: 4 kind tests, 1 missing-parameter test) are carried by domain/programs (tests-coverage.tsv) |
| 6 | Where operator knowledge in the cut lives | Plan matches the typed `OperatorCall` variants it needs (select, axis, antijoin, the joins); borrow selected items and expressions directly | Made | the passes already match select and axis; read the typed payloads in place |
| 7 | The computed-column stop (section 7, row 22) | Computed columns are typed and checking continues; up to 694 mutant oracle rows change from accepted to refused | Accepted | one lowering with typed columns |
| 8 | Review check A2 for a domain concept | A2 reads, for a domain crate, "one trait per concept, named for its directory, its methods the ones its callers ask for"; `Lower` keeps `lower`, `logical` and `judge` | Accepted | `lower` and `judge` share the one lowering (REQ-PLAN-4); three services would hold three copies of it |
| 9 | A lint load and the typed checks (owner decision D3) | A lint load only LOWERS each rule. The full typed checks run only for a rule that lowering already refused, to produce its message, as build 139 (`sdk/.../session/entry.rs:173-203`, `rule_error` -> `validate`). A rule with a typed fault that lowers still runs. `ryo query validate` always runs the full check. | Made | the code's way (owner: "3. not following") |
| 10 | Binding merge | Rewrite supplied addresses before sharing, use the active slice or ordinary cut and return owned slots by binding | Made | reading of shared.rs:17-53 and batch.rs:442-446 |
| 11 | Judge with observations | Preserve the typed checked count or its deferred error on the unified walk. Without observations count runnable steps. | Made | Reading of assembling/service.rs:136 and typecheck/use_case.rs:141-160. |
| 12 | How the kind check matches a word | Per rule, in build 139's `asked` order; exact words compared directly; each pattern bound through `Compare::bind` when asked and tested against each kind with `BoundComparison::holds`, as `names_kind` builds its matcher per call (kind_check/service.rs:116-117); nothing kept across rules | Made | the code's way (review finding 10) |
| 13 | An observing rule's pack with an unplanned rule | The `Emits` rule is unplanned with `PlanError::UnplannedPack` (one "unplanned {alias} {reason}" line per unplanned rule in recording order, joined by "\n", producers `producer {i}`, lower.rs:100, :211-216); a single `NotGiven` refusal is `PlanError::Unplanned(NotGiven)` (lower.rs:211-213) | Made | the code's way (review finding 8; ledger L27) |
| 14 | What the two seams' values carry | `Steps` carries per rule its split plan with each step's output shape, each relation input's `PlanRelation`, its catalog scope and child extent, the hosted relations with `File` cells and the emit, so `cut` needs nothing else; `partition::service::partitioned_rule(RuleCut, RuleSlice, scopes)` constructs a cut; Steps exposes calls, reader adjacency, shape and shape-preserving replace, emitted, emit and direct base facts | Made | structure (review findings 1, 2) |
| 15 | Where each relation input's source and shape live | `Plan.relations: Vec<PlanRelation>` (name, `RelationSource`, `Shape`), so logical declares only reached inputs and retains the fallback relation address; `logical` builds tree inputs with `Catalog::tree_reading` (build 139's `native_of`, finish.rs:603-611); the cut's `origin` (demand.rs:191-298) and `native_child` (:485-495) move into `partition/service.rs` | Made | structure (ledger L21, L62; review findings 3, 4) |
| 16 | Lowering and admission at load | Lower observers with their batch, read producer output by ordinal, and partition from retained shapes. Prepare the merged bindings once per compatible load and target language before spread. | Accepted | Owner D7: "because we had many forks of perf gians we want the best of all" and "i thought we were aligning on moving the speed upgrades in right off the bat"; upgrades.md sections 2 and 3 |
| 17 | D8: self-contained contract tests | Plan exports no test code and has no Cargo features. Its private tests cover its own services and mock imported traits locally, including Instruments. | Accepted | Owner D8: "we should just assume that contract is correct and we're just running that crate". |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Residual typing and split cost | integrator | Measure the part of 103 ms left, residual append calls and the unsplit TypeScript/Rust start-up causes. One plan across module catalogs is unsettled; retain the per-rule split. |
| every operator's output shape follows from its inputs' shapes alone (`OperatorCatalog::shape`) | domain/operators | build 139's schema read also used the run for host and observation schemas; not checked arm by arm |
| resolving `WorkerRule.given` before spread (build 139's `ReaderPlan::add`, shared.rs:17-40: one alias per host table and per layout part) and answering an aliased base's rows | domain/programs, application/execute | the binding's data; plan declares and rewrites the supplied address (section 10 row 10) |
| the per-file reader of a `NodeDemand` applies `Catalog::effective_extent` with the language's expansions | application/execute | build 139's `extent_of` (finish.rs:595-601) reads the run; plan keeps the catalog's extent |
| an observation's kinds follow from its producer's plan in the same lowering | domain/plan | argued, not checked |
| no `tm check` on a skeleton of the crate | integrator | nominal-type rules may object to `Box<[u8]>` and the context table's carried shape |
| inline `path:line` references in sheet prose | domain/plan | read by hand once, not script-checked; the `@rev:path:line` quotes are script-checked |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
