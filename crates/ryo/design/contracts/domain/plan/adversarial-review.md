# Adversarial review: domain/plan (bead ryo-fmx3.1.13.23.4.57, 28 Nov)
Read: COMMON.md, plan sheet.md and api.txt, review.md, perf-gains.tsv, table spike.md, and the programs, operators, ryoql,
relations, validate, execute and sdk listings. Code read at TIP 2a207464c (git show only). Checks were clean before the
edits (quotes 1,510/0, types 552/0, graph 21/0).

## Blocking (each: where; the failure; the fix, applied unless marked "other sheet")
1. **`logical` cannot be written.** api.txt:25 `logical<'p>(&self, &'p Plan) -> LogicalProgram<'p>`. Operators'
   `LogicalNode<'p>` borrows `PlanInputList<'p>(&'p [PlanInput<'p>])`, and `TreeInput<'p>` borrows `&'p [TreeColumn]`
   (operators api.txt:63,66,70). `Plan` owns no input lists, so nothing lives for `'p`. Fix: the continuation form
   `logical<R>(&self, &Plan, impl FnOnce(&LogicalProgram<'_>) -> R) -> R`. The lists live in the call's frame, and
   programs runs operators' `plan` inside it. Every caller holds `L` generic, so the generic method is fine.
2. **One pack per call, but programs lowers the whole load once.** api.txt:26 takes one `&PackPrograms` with one
   `fragments` catalog. Programs sheet.md:240,256 calls `lower` "over the whole load" with "ordinals across packs".
   Lowering per pack gives separate `StepNumber` spaces: no steps shared across packs, and a merge again (review B4).
   Fix: `lower(&self, LowerRequest<'_>)` with `packs: &[PackPrograms]`. `RuleOrdinal` is the position across packs.
3. **`RuleCut::Whole` mixes two opposite cases (gain 7).** The tip has three outcomes (batch.rs:155-160, 181,
   202-204): (a) `scope_only`: every base is project-held, hosted or `filesystem.file`; `closed` is true, there is no
   cut, and the whole rule runs in the project phase. (b) `!wide`: `closed` is false, there is no cut, and the rule
   never enters the cross-file phase. (c) `wide`: a cut. The draft's `Whole` is both (a) and (b), and sheet 7 row 7
   says `Whole` means "never enters the cross-file phase", which is wrong for (a). Fix:
   `RuleCut::{FileLocal, ProjectOnly, Split(Cut)}`.
4. **`Crossing.nodes` drops two of the three node maps.** api.txt:59 has one `Option<NodeDemand>`. `Partition` has
   three maps (partition.rs:37-39, 488-494), and the executor reads them separately: `ancestor_domains`
   (frontier.rs:37, 81, 117) and `domains` falling back to `reach` (pairs.rs:410, contribution.rs:100-103). A builder
   would have to invent the mapping. Fix: `domain: Option<NodeDomain { step, nodes }>`, `ancestor: Option<StepNumber>`
   and `reach: Option<NodeDemand>`.
5. **A shared step's scope is per rule, but a logical node has one scope.** `LogicalNode.scope` is one value
   (operators api.txt:63). File-locality is computed per program: the one subtree-class step (partition.rs:154-172)
   and the loose-slice exclusion over the program's readers (:63-97). With steps hash-consed across rules (row 20),
   two rules can disagree on a shared step. Fix (sheet 5a): a logical node is a (step, scope) pair. A step that rules
   disagree on becomes two nodes; every other step is one node, so row 20 sharing holds.
6. **Relation numbers have no table.** Operators' `Base(RelationInput)` and `TreeInput.relation` are numbered "as
   `plan` numbered it" (operators api.txt:68,81), but `Plan` publishes no number-to-relation table. Programs needs one
   for `FilledRead.relation` and `RuleReads.declared` (programs api.txt:69-70). Fix: `Plan.relations:
   Vec<RelationName>`, indexed by `RelationInput`.
7. **Rules have no ordinal.** Operators' `emit(RuleOrdinal, ..)`, `FrontierPlace.rule` and `BoundObservationPlace.rule`,
   and programs' `cut(RuleOrdinal)` and `RefusedRule.rule`, all key by `RuleOrdinal`. `PlannedRule.rule` and
   `UnplannedRule.rule` are `RuleId`, and the plan's `ObservationProducer.rule` is `RuleId` while programs' `Producer`
   (the same concept) is `RuleOrdinal`. Fix: those three fields become `ryo_operators::RuleOrdinal`. `RuleId` stays on
   `PackRule`.
8. **`unknown_kind(&Plan)` cannot name a rule.** The draft runs it over the one pack plan; the tip runs it over one
   program each (check_session.rs:131). The draft also asks `CompareUseCase::holds` once per (word, kind) pair, while
   the tip compiles a word's regex once and matches it against every kind (kind_check/service.rs:116-117). Fix: the
   kind check moves into `lower` (`LowerRequest.kinds`). Each rule's first unknown word goes to `Plan.unplanned` as
   `PlanError::UnknownKind` (`UnplannedRule.reason: PlanError`). Each word is bound once per load, and the
   `unknown_kind` method goes. `judge` keeps validate's "empty vocabulary: not asked" (typecheck use_case.rs:147).
   `lower` asks always, as `kinds::unknown` does (kinds.rs:11-31).
9. **The layout slice is made private, but programs keeps `layout`.** Sheet 5c leaves `layout` with programs, and
   `layout` is `with_file_slice`'s answer (batch.rs:182-198). api.txt:112 makes `with_file_slice` private in plan.
   Fix: `PlannedRule.slice: Option<FileSlice { relations, steps }>`, computed in `lower`. Asking the language whether
   it can answer stays project's (`project::layout`).
10. **The cut lacks the shapes of language-declared bases.** The tip declares each base's columns from the readers
   (`catalog.declare_bases`, batch.rs:165). `lower` is handed only the hosted relations. Fix:
   `LowerRequest.declared: &[DeclaredShape { name, shape }]`. Programs' `DeclaredRelation` has the same fields: other
   sheet.
11. **The plan cannot walk or renumber its steps (other sheet: operators).** Step inputs are an operator list:
   `finish_plans::service::inputs` and `extend_inputs` (service.rs:27,34), and `SharedSteps::append`'s match over every
   variant (shared.rs:19-…). Plan api.txt:110 gives them to operators, but operators' listing has neither. Without
   them, plan's hash-consing, reach, cut and kind check need a sixth operator list. Needs:
   `OperatorCall::inputs(&self)` and a renumbering (`for_each_input_mut`) on operators.
12. **Smaller viability gaps.** No `impl LowerUseCase for LowerUseCaseImpl<C>` line, and `C` is not bound
   `Send + Sync`, which the trait needs. `IMPORTS` omits symbols, though `CompareUseCase::holds` takes
   `ryo_symbols::TextBytes`. The api.txt header still says the relations names are not on the relations listing; they
   are (relations api.txt:178-185). Fixed.

## Performance (rows of perf-gains.tsv naming domain/plan)
| Row | Survives? | Trace through the draft (after the fixes) |
|---|---|---|
| 1 | yes, after B2 | One `lower` per load. The cut runs inside it once per rule, keeping ceb2047110's one readers index per rule (partition.rs:355-363). Risk: a rule's loops (`reached = vec![false; plan.nodes.len()]`, :334-347) over the whole pack plan instead of the program plan make the work rules x pack steps. Compute each rule's cut over its own reached steps (query_batch's walk, lower.rs:186-193). Sheet 7 says so |
| 7 | at risk before B3 | `ProjectOnly` and `FileLocal` must stay apart, or a scope-only rule is run per file or a file-local one is carried. After B3, `FileLocal` is the "leaves the cross-file phase" bit |
| 8 | at risk before B2 | Per-pack lowering would be one lowering per pack (and the merge). After B2, one lowering per load |
| 16 | yes | `pushdown::mark` stays private in `lower`. The pushed filter rides in operators' `SelectArguments` |
| 20 | yes, small loss | Hash-consing in `lower` shares equal steps. B5 splits only steps whose scope differs. Lost: the tip's per-reader merge also unifies `Base` names bound to one host table (`Rc<Table>` key, shared.rs:21-37). That is request data the lowering cannot see. Rare, not measured; recorded in sheet 7 |
| 35 | yes | One `StepNumber` space, so operators' `StepSummary` is shared by step identity |
| 40 | yes | In process, no pack bytes |
| 27, 46 | lost rows | nothing to keep |

Per-cell lesson of the table spike: the plan's table types (`ColumnName`, `ColumnNumber`, `Shape`) are data read when
rules load. Nothing in this listing is read per row or cell, so the spike's costs (a reader per cell, the dedup read by
cell, a writer's first column size) cannot arise here. The lines stay UNPROVEN while the spike fails.

Runtime reads of the cut (per file, through programs): `Cut.steps[step]` is O(1), as the tip's `Vec<bool>`. `crossing`
is now sorted by step, so a lookup is a binary search where the tip used a `BTreeMap`. `CrossingKey.text` bytes must be
interned once at load by programs, as `bind` does today (check_session.rs:667-669), and never compared as bytes per row.
That last point is the programs sheet's (listed below).
Start-up: shapes are computed once per shared step in `lower` (via `CatalogUseCase::shape`) and again in operators'
`plan`. The tip did it once per program per admission (103 ms of Python start-up), so this is no loss. Handing
`lower`'s shapes to `plan` is room, not drafted.

## Not blocking
- Owns contradicts the cut. Section 1 says which columns an operator reads is operators'. The cut's column pass
  (partition.rs:373-433, matching select, axis and antijoin) and its locality test (`classify`) read typed arguments
  per operator. New decision 6 in the sheet (recommend: a typed match in plan now, as the passes already do).
- The 5a prose says `lower` puts a rule with no emit in `unplanned`. The tip's lowering never writes
  `RuleEmit::Unwritten` (expansion/service.rs:129 always writes `Written`); callers refuse `Unwritten` with
  `MissingEmit`. The prose is fixed, and `RuleEmit` is kept: a designed contract is not dropped for having no
  producer.
- The capture separator is always "/" (batch.rs:233, check_session.rs:333). It moves inside `lower` as a constant, so
  `LowerRequest` needs no field for it.
- `Cut.steps` is pack-wide per rule: rules x steps bytes, about 2.5 MB for 413 rules over about 6,000 steps (estimated,
  not measured). It is kept, because every runtime read is O(1). A sorted per-file step list is the alternative if
  memory says so.

## Needs other sheets
- **domain/operators:** add `OperatorCall::inputs(&self)` and a renumbering of a call's input steps (blocking 11). Add a
  bound form of `CompareUseCase` (bind a word once, then test each kind) so the kind check does not compile a regex
  per pair (blocking 8). If decision 6 goes the other way, add a per-call "columns read of an input".
- **domain/programs:** call `lower(LowerRequest)` once with every pack. Call `logical` in the continuation form. Read
  `RuleCut::{FileLocal, ProjectOnly, Split}` in place of `Whole` and `Admission.closed`. Read `PlannedRule.slice` for
  `layout`. Replace `DeclaredRelation` with `ryo_plan::DeclaredShape`, and its `Producer` with
  `ryo_plan::ObservationProducer` (same fields). Make `RuleRefusal::UnknownKind` carry `ryo_plan::UnknownKind`, and map
  `PlanError` to it. Intern `CrossingKey`/`NodeDemand::Column` keys once at load. Move `ParameterName` down to plan
  (today `RuleContext.parameters` keys by `Box<str>`).
- **application/project:** read the `RuleCut` variant names above (project sheet.md:372 names `RuleCut`).
- **domain/ryoql:** expose a declared parameter's kind, typed, for `judge`'s placeholders (keeper.rs:33 calls the
  crate-private `parameter_kind_named`).
- **edges/cli, edges/sdk:** construct `LowerUseCaseImpl` as before. Nothing else changes.
