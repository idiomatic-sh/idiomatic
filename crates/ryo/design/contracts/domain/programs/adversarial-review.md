# Adversarial review: domain/programs (bead ryo-fmx3.1.13.23.4.58, 28 Nov)
Reviewer: fresh; wrote nothing here. Read COMMON.md, programs sheet.md and api.txt, review.md, perf-gains.tsv,
table/spike.md, and the sheets the interface names (plan, operators, symbols, relations, ryoql, table) and its callers
(lint, execute, screen, project). Code read at TIP 2a207464c through `git show`. Line numbers below are the
pre-review api.txt and sheet.md unless marked "now".

## Blocking (contract viability)
**V1. `load` cannot be written against plan's `lower`: one pack against many.** programs api.txt:31 takes
`packs: &[PackSource]` and sheet 5a says "plan `lower` over the whole load (one lowering)"; plan api.txt `lower(&self,
&PackPrograms, &[HostedRelation]) -> Plan` takes one pack. A builder must invent either a cross-pack merge or N plans,
and `Programs::plan()` returns one `PhysicalPlan`. The tip does merge across catalogs, per visit
(`check_session.rs:951-989`). Fix: decision 7 (recommend plan lowers every pack into one plan); needs plan.

**V2. Rule identity does not meet plan's.** Plan keys `PackRule.rule`, `ObservationProducer.rule`,
`RuleContext.parameters`, `PlannedRule.rule`, `UnplannedRule.rule` by `RuleId`; ryoql's `ParsedPack` carries no ids;
programs' `RuleSource` (api.txt:37) had no id and `Producer` named rules by `RuleOrdinal`. Load had to invent ids.
Fixed: `RuleSource.rule: &RuleId` and `role: RuleRole` (plan's `PackRule.role`; nothing could say "loaded only as a
producer").

**V3. Two definitions of one concept (observations, refusals).** `ObservedInput`/`Producer` (api.txt:32, :36) restate
plan's `ContextObservation`/`ObservationProducer`, which `lower` takes anyway (a conversion per rule).
`RuleRefusal::{MissingParameter, NoEmit, UnknownKind, Unplanned, Unread}` (api.txt:48-54) restate plan's
`PlanError::{Unplanned(NotGiven), MissingEmit, UnknownKind, Unplanned, Unplanned(Unread)}` with `Box<str>` fields:
the byte-identical sentences would live in two crates. Fixed: `observes: &[ryo_plan::ContextObservation]`;
`RuleRefusal = Plan(PlanError) | Operator(OperatorFault) | UnknownRelation`.

**V4. "Every failure is one rule's" is not deliverable from the calls load makes.** operators api.txt:17
`plan(..) -> Result<PhysicalPlan, OperatorFault>` fails the whole merged program; plan's `unknown_kind(&Plan, ..) ->
Option<UnknownKind>` answers once per plan, not per rule. With one merged plan, one bad rule refuses the load or the
refusal cannot be attributed. The tip checked each program alone (`Program::refuse_unknown_kind`, per-rule
`Admission::prepare`). Not fixable here; needs operators and plan. Sheet 5a and section 6 now state it.

**V5. Per-rule `reads` cannot be computed from what operators and plan hand back.** `PhysicalPlan::demands()`
(operators api.txt:250) is plan-wide `(RelationInput, Demand)`; no read gives a node's inputs or a rule's demands; and
nothing maps `RelationInput(u32)` to a `ryo_relations::Relation` (plan's `logical` returns only the
`LogicalProgram`). `FilledRead { relation, demand }` per rule is therefore invented. Likewise `BoundEmit.node` needs
"step n is `PlanNodeId` n" and "the ordinal given to `LogicalProgram::emit` is the load's `RuleOrdinal`", stated
nowhere. Needs plan and operators.

**V6. An unclaimed file had no reads.** `reads(rule, LanguageNumber)` (api.txt:65); the tip binds with
`parser: Option<&L>` (`check_session.rs:604`) and execute's `Prepared.language` is an `Option`. Fixed:
`reads(rule, Option<LanguageNumber>)`.

**V7. What execute ORs per file had no home.** The tip's per-file demand reads `executable`, `lines`, `renders`
(`check_session.rs:683`, `:114`, `:1036`); `RuleReads` had none, and section 11 left `executable` untraced. Fixed:
both filesystem relations are `filled` entries; `TreeNeed::Render` added.

## Blocking (performance)
**P1. Row 13 (parked: ten cores 3.619 -> 1.380 CPU-s): the per-worker bind survives under execute's name.** Sheet
5d sent "worker-bound filter words" to execute; execute api.txt:129 sends `visit`'s set-up back "to domain/programs";
project api.txt:89, :104 send `ColumnDemand` and `Registry::identify` here; programs had neither. Today they are per
worker per visit: `run.sym(w)` (`check_session.rs:668`), `Projection::bind` over a fresh `Exec` (`:672`),
`registry.identify` (`:676`). That is the bind the 1.637 s against 0.351 s measures. Fixed: `crossings(rule) ->
&[BoundCrossing { output: CrossingOutput, keys: [BoundKey { column, word: TextId }] }]`, interned before `freeze`;
`ColumnDemand` is plan's `Crossing.columns` through `cut`.

**P2. Row 8 (888 -> 586 M) depends on V1.** As drafted, a call with two module catalogs lowers twice and cannot hold
one plan. Decision 7.

## Non-blocking
- **N1. `Send + Sync` did not follow from the bounds.** `LoadUseCase: Send + Sync`; ryoql's `ParseUseCase` has no
  supertraits and operators' `PlanUseCase` is `Sync` only, so `impl LoadUseCase for LoadUseCaseImpl<P, L, O>` would not
  compile. Fixed in the impl line (`P: Send + Sync`, `O: Send`).
- **N2. Table types not marked.** COMMON item 2 marks every line naming a table type UNPROVEN until the spike passes;
  the header said the spike "does not gate this listing". The spike FAILED. Fixed: header and the three lines
  (`DeclaredRelation`, `BoundEmit`, `BoundKey`) marked; the spike's lesson (nothing per cell through a contract) does
  not touch programs: no read here is per cell.
- **N3. Hot-path crossings, traced.** Per file: `reads`, `emit`, `cut`, `crossings` once per enabled rule, each an
  index into a flat array, borrowed, concrete type, no `dyn`, no allocation (now stated in 5d). The per-file fact
  union was a `[u64; 2]` OR (`check_session.rs:566`, `:1037`), memoised per job set (`:1048`); `filled` as a list is
  one pass per enabled rule into a relation-indexed scratch, same order, provided execute keeps the memo (stated).
- **N4. Copy at load.** `ParseUseCase::parse(&PackTexts)` takes owned texts, so load copies every rule and fragment
  text once per call; off every per-file path, kept (stated in 5a).
- **N5. Refused rules.** The `Programs` reads had no stated behaviour for a refused ordinal. Now: defined for
  `accepted()`, panic otherwise.
- **N6. Hosted declarations across one call's requests.** One `hosted` list per load; lint merges every request.
  Decision 6 added with a recommendation.
- **N7. Memory: one plan across every language.** A worker's `FileBuffers` spans every rule of the load; resetting
  it per file must cost what the file touched, not the plan's node count. Section 11 already named it; now under row
  13 and in "needs other sheets".

## Perf rows traced through the draft (after fixes)
| Row | State | Survives? |
|---|---|---|
| 1 | live | yes: the cut is computed once in plan's `lower`, read by `cut(rule)` |
| 8 | live | only with V1 (plan's `lower` over every pack) |
| 13 | parked | yes after P1 and with operators' `PhysicalPlan: Send + Sync`; risk N7 |
| 25 | live | yes: in-process `logical` then `plan`, no codec |
| 32, 41 | live | yes, inside operators' `plan`; per-rule faults need V4 |
| 46, 48 | lost | restored in kind (one opaque frozen set; one load per call) |
| 49 | live | yes: screen's `prepare(&Programs, ..)` once per language |
| 6, 14, 20, 53 | live/parked | yes: one `load` per call, skippable on a full hit, one plan, `cut` for replay |

## Needs other sheets (not edited here)
- **domain/plan**: (a) `lower` takes every pack of a load and returns one plan (V1, decision 7); (b) `unknown_kind`
  answers per rule (`Vec<(RuleId, UnknownKind)>` or a `rule` argument) (V4); (c) `logical` also answers which
  `ryo_relations::Relation` (or declared `RelationName`) each `RelationInput` is, states step n = `PlanNodeId` n, and
  numbers `LogicalProgram::emit` by the rule's position over all packs (= programs' `RuleOrdinal`) (V5); (d)
  observations are pack-wide in `RuleContext`; two rules observing different producers under one name must be
  scoped per rule (`PackRule` gains its observations) or refused; (e) `ParameterName` should live in plan and key
  `RuleContext.parameters` (today `Box<str>`), so plan, programs, lint and the SDK share one type.
- **domain/operators**: (a) `plan` reports faults per rule (e.g. `PhysicalPlan` plus `refused: [(RuleOrdinal,
  OperatorFault)]`, emits of faulted nodes dropped) instead of failing the program (V4); (b) a per-rule or per-node
  demand read (`PhysicalPlan::rule_demands(RuleOrdinal) -> &[(RelationInput, Demand)]`) (V5); (c) `FileBuffers`'
  per-file reset proportional to the nodes run, not `node_count()` (N7).
- **application/project**: api.txt:89 (`ColumnDemand`) and :104 (`Registry::identify`) now resolve to plan's
  `Crossing.columns` via `Programs::cut` and `Programs::crossings`/`BoundCrossing.output`; cite them.
- **application/execute**: read `Programs::crossings` for the cut's bound keys and shared outputs instead of binding
  per worker; call `reads(rule, prepared.language.map(|l| l.number))`; keep the per-job-set memo of the fact union.
- **inbound/lint**: sheet step 3 matches `RuleRefusal::MissingParameter`; it is now
  `RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::NotGiven(name)))`; lint fills `RuleSource.rule`/`.role`
  and `observes` with plan's `ContextObservation`.
- **application/screen**: `prepare` takes `&FrozenDictionary` beside `&Programs`, which already lends `symbols()`;
  drop the parameter or say why it differs.

## Not checked
- Whether plan's lowering refuses a producer `RuleId` outside the load (section 6 keeps the test; lint refuses it).
- `Supply`'s four answers against every case of `bind` (still the sheet's own open item).
- No `tm check` on a skeleton; `Option<LanguageNumber>` and `Result<&_, &_>` may meet the nominal-type rule.
