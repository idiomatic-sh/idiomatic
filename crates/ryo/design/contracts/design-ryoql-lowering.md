# Removing ryoql's older lowering (design for ryoql decision 1)
STATUS: drafted 28 Nov 2026, bead ryo-fmx3.1.13.23.4.109; not reviewed. The sheets are not edited here: the pass reshaping domain/* applies this.
Read at TIP = 2a207464c (git show only, no Cargo). Q = `crates/ryo/crates/query_language/src/domain`. Oracle = `build/ports/stage2/validate-oracle/`.
## 0. The design in five lines
1. One lowering: plan's. The older lowering (18 modules, its `PlanStep`/`Operation`, its step count, its headings) is deleted in the same landing.
2. The typed checks become one private concept of plan, `typing`: each step plan's expansion makes gets its typed columns (name, kind, closed words) once, hash-consed with the step, and every refusal that needs an input's columns is decided there.
3. Argument-shape refusals are decided where plan already reads arguments (`given`, `operators`, `filters`), so each operator's arguments are read once, not twice.
4. Places need no span map: every span is already on the syntax nodes plan lowers; the origin (source, trace) is built by plan's expansion as it inlines a fragment, as ryoql's linker builds it (`expanding/service.rs:111-116, 258-262, 353-357`).
5. Plan answers a placed refusal as ryoql's own `CheckError` (`PlanError::Refused`), so validate and `query run` print it through the same `From<CheckError> for RefusedQuery`: same bytes.
## 1. Every refusal the older lowering makes (the true count)
`pub(crate) enum LoweringError` (`Q/lowering/errors.rs:8-243`) has 33 variants: **32 refusals plus the `Located` wrapper**, made at **69 sites** in 12
files; `BadArgument` alone has 25 reasons (`ArgumentFault`, errors.rs:246-277) set at 38 sites and built by one fn (`resolving/service.rs:271`).
All reach the typed checks through `lower_with_observations` (typecheck `use_case.rs:120-129`) and `unresolved` (typecheck `service.rs:32-85`):
`Type` for KindMismatch, OrderNotNumber, UnknownWord, NotText; `UnknownRelation` for UnknownRelation; `Invalid` for the rest. Place codes:
**call** = the written `Call.span`; **stmt** = the `LetStep.span` (the old `builder.span`; the emit's span at the emit); **cond** = the comparison's
span; **fn** = the applied function's span; **origin** = the `Located` wrapper's `QueryOrigin` (source, statement span, import/call trace).
Decided-at codes: **G** plan's argument reading (`given`/`operators`, tip `plan_lowering/{given,operators}`), **T** plan's new `typing`,
**X** plan's `expansion` (`inlined`, `rule_emit`), **F** ryoql's front (stays in `check`), **D** deleted (no refusal in the one lowering).

| # | Variant | Sites (file:line under Q) | Message | Place | At |
|---|---|---|---|---|---|
| 1 | SemanticArgument | rendering:40 | semantic call has an extra or repeated argument `{name}` | call | G |
| 2 | CrossFileSemantic | rendering:54 | semantic call requires per-file input | call | T (locality) |
| 3 | InvalidSemanticLiteral | rendering:90,142,157,160,163,166 | semantic call has an invalid context or width | call | G |
| 4 | SpanBoundsArgument | spanning:116 | span-bounds has an extra or repeated argument `{name}` | call | G |
| 5 | SourceMatchesArgument | substituting:52 | source-matches has an extra or repeated argument `{name}` | call | G |
| 6 | CrossFileSourceMatches | substituting:65 | source-matches requires per-file input | call | T (locality) |
| 7 | SourceMatchesLinePair | substituting:86 | source-matches requires both `base-line` and `line-output`, or neither | call | G |
| 8 | SourceMatchesCapturePair | substituting:119 | source-matches requires `capture` with `capture-output`, and ... `base-line` | call | G |
| 9 | SourceMatchesCaptureMissing | substituting:167 | source-matches regex has no named capture `{name}` | call | G |
| 10 | SpanArgument | spanning:43 | span-between has an extra or repeated argument `{name}` | call | G |
| 11 | CrossFileSpan | spanning:56 | span-between requires per-file input | call | T (locality) |
| 12 | CrossFileSpanKey | refusing:86 | a step keyed on spans alone needs per-file input; key it by `file` or a node as well | stmt | T (locality) |
| 13 | MixedVertices | refusing:123 | a closure, follow or cycles step needs a source and a destination of one kind | stmt | T |
| 14 | TooManyComparisonOrigins | comparing:332 | too many comparison source origins | cond | D (u32 overflow of a table only the old lowering has) |
| 15 | Located (wrapper) | assembling:161 | `{error}` | origin | X (the source frame, section 2) |
| 16 | FragmentContract | assembling:188,200,212,238,255,263 | `{message}` (input did not link / not a relation source / unknown relation cell type / expected column `a` of type `t`, found `b` of type `{:?}` / expected n columns, found m / the returned step was not produced) | origin: input span, else the fragment's `output_span` | X (`inlined`: inputs before its lets, output after) |
| 17 | DuplicateOutput | calling:130,151,173,359 rendering:94 reshaping:252 spanning:75,138,145 substituting:151,262 traversing:136,216 | output column `{name}` already exists | call | T |
| 18 | InvalidRegex | comparing:303 substituting:159,269 | invalid regular expression: {reason} | cond / call | G (the literal is parsed where it is read) |
| 19 | UnknownRelation | resolving:169,206 | no relation named `{name}` | source span | F (`ValidationError::UnknownRelation` decides first; :169 is a u32 overflow) |
| 20 | UnknownStep | resolving:141 | no step named `{name}` above this line | stmt | F (`ValidationError::UnknownStep` first; plan's `PlanLoweringError::UnknownStep` stays the guard) |
| 21 | UnknownColumn | resolving:32 comparing:198 | no column named `{name}` here | stmt; the emit's subject/key under the emit origin | T; X (`rule_emit`) |
| 22 | ComputedColumn | joining:76 selecting:69 | a select here keeps only the columns it reads, not one computed by a function | stmt | D (decision A) |
| 23 | NegatedCondition | selecting:261 | a where here tests conditions as written, not a negated one | stmt | D (plan lowers `not`; the old lowering could not) |
| 24 | UnknownSide | joining:150 | no side of the join is named `{alias}`; the join reads {sides} | stmt | T |
| 25 | UnknownSideColumn | joining:199 | the side `{alias}` of the join has no column named `{name}` | stmt | T |
| 26 | UnknownParameterType | assembling:47 | no parameter type `{name}` | `ParameterDeclaration.span`, never wrapped | F (ryoql resolves `CheckedQuery.parameters`) |
| 27 | KindMismatch | calling:370,395 comparing:293 rendering:84,154 spanning:71,132 substituting:73,95,256 | cannot compare these two sides | call / cond | T |
| 28 | OrderNotNumber | resolving:369 | `{operator}` orders by a number, and its order column `{column}` is not one | call | T |
| 29 | WrittenRowWidth | reshaping:282 | row {row} of `rows` has {found} cells, and `columns` names {expected} | call | G |
| 30 | NotText | comparing:158,283 | `{function}` takes text, and its argument {n} is not text | fn / cond | T |
| 31 | FunctionArity | comparing:148 | `{function}` takes {takes} | fn | G (`filters::function`) |
| 32 | UnknownWord | comparing:364 | `{word}` is not a {column} of {owner}; the {column}s are {words} | cond | T (closed words ride on the typed column) |
| 33 | BadArgument | resolving:276, reasons set at calling:61,64,224,251,270,283,384,435 combining:34,61,139 iterating:59,66,82,104 joining:300,311,322,336,344 reshaping:171,178,188,195,275,320,328,341 resolving:256,293,313,326,342 traversing:43,55,273,280,302 | `{operation}` cannot use its argument `{argument}`: {reason} | call | G; T for the 7 reasons that read input kinds (SameColumns, MatchingGraphEntities, MatchingGraphKeys, NumericGraphOrder, MatchingStates, ExpectedTextColumn, SiblingOverTree) |

Totals: G 12 (and 18 of BadArgument's reasons), T 13 (and 7 reasons), X 2, F 3, D 3. Two surface only outside a plain validate: ComputedColumn
(`query run`'s headings, and validate with observations, `use_case.rs:52-59, 157-160`) and TooManyComparisonOrigins (never in practice).
## 2. How the place reaches plan, and the exact new lines
**Spans.** Every span in the table is a field of the ryoql syntax plan's expansion already walks (`Call.span`, `LetStep.span`, `QuerySource.span`,
the condition's and applied function's spans, `FragmentInput.span`, `FragmentProgram.output_span`, the emit's span). Nothing new crosses.
**Origin.** Expansion keeps a private `SourceFrame { source: QuerySourceId, trace: Vec<QueryTraceSite> }`. The rule's frame is its root source;
`inlined` pushes the import site (`ImportDeclaration.span`) and the call site (`Call.span`) for the target fragment, as `link_checked` does. A typed
fault is wrapped `CheckError::Located { origin: QueryOrigin { source_id, span: <stmt>, trace }, error }`; a contract fault takes the input span or
`output_span`, as the linker's contract origin does. Rejected: (a) `judge` lowering `CheckedQuery.linked` (places free, but a second input form
beside the lint path's root + modules: two paths); (b) a span map keyed by `StepIdentity` (linker-assigned; plan's expansion never sees them).
**Order.** Per statement: fragment input contracts, then the call's or select's reading and typing, then spans-alone and mixed vertices, then the
step is built; the fragment's output contract after its lets; the emit last. This is `lower_with_observations`' order (assembling.rs:90-135) inside
plan's existing statement-order walk (`expansion/service.rs:148-158, 384-425`). A plan-only refusal (`OperatorArgument`, `UnnamedColumn`, ...) of a
statement comes after that statement's typed checks.
**Lines for domain/ryoql/api.txt** (no Option, no bare primitive):
```
pub struct ryo_ryoql::CheckedQuery { pub source: ryo_ryoql::QuerySourceId, pub root: ryo_ryoql::WrittenProgram, pub modules: ryo_ryoql::ParsedModules, pub linked: ryo_ryoql::WrittenProgram, pub parameters: Vec<ryo_ryoql::PlanParameter>, pub observations: Vec<ryo_ryoql::BoundObservationInput>, pub hosted: Vec<ryo_relations::HostedRelation>, pub reads: Vec<ryo_relations::RelationName>, pub operators: Vec<ryo_operators::OperatorName> }  [changed: - outcome; + source (the root's id: the place's frame); + hosted (typing reads hosted columns, the old Builder did)]
pub enum ryo_ryoql::DeclaredType  [new: a declared parameter type, resolved at parse: plan reads kinds without ryoql's private `parameter_kind_named`]
pub enum ryo_ryoql::DeclaredType::Known(ryo_ryoql::ParameterType)  [new]
pub enum ryo_ryoql::DeclaredType::Unknown(ryo_ryoql::TypeName)  [new: `check` refuses it, Invalid at the declaration, "no parameter type `{name}`" (row 26)]
pub struct ryo_ryoql::ParameterDeclaration { pub parameter: ryo_ryoql::WrittenParameter, pub kind: ryo_ryoql::DeclaredType, pub span: ryo_ryoql::QuerySpan }  [changed: `kind: TypeName`]
# removed: pub enum ryo_ryoql::Checked, ::Deferred(CheckError), ::Lowered { headings, steps }
```
**Lines for domain/plan/api.txt:**
```
pub fn ryo_plan::Lower::judge(&self, &ryo_ryoql::CheckedQuery, &ryo_relations::KindVocabularies) -> Result<ryo_plan::JudgedQuery, ryo_plan::PlanError>  [changed: answers JudgedQuery; the `Deferred` precondition goes; observations lowered as bound inputs typed by their declared columns]
pub struct ryo_plan::JudgedQuery { pub steps: ryo_operators::StepCount, pub headings: Vec<ryo_table::ColumnName> }  [new: headings = the emit step's typed columns in order, what `Checked::Lowered.headings` gave `query run`]
pub enum ryo_plan::PlanError::Refused(ryo_ryoql::CheckError)  [new: always `Located { origin, error: Type | Invalid }`; Display = the CheckError's]
pub struct ryo_plan::PackRule { pub rule: ryo_plan::RuleId, pub source: ryo_ryoql::QuerySourceId, pub program: ryo_ryoql::RuleProgram, pub role: ryo_plan::RuleRole }  [changed: + source, the lint path's frame]
```
**Private concept `domain/typing/` in plan** (generic, no dyn):
```
interface.rs  pub(crate) trait Typing { fn typed(&self, written: WrittenStep<'_>, inputs: &[&StepColumns], frame: &SourceFrame) -> Result<StepColumns, TypedFault>;
                                         fn contracted(&self, side: ContractSide<'_>, columns: &StepColumns) -> Result<(), TypedFault>;
                                         fn emitted(&self, emit: &WrittenEmit, columns: &StepColumns) -> Result<(), TypedFault>; }
service.rs    pub(crate) struct TypingService<'c, S: ryo_operators::OperatorCatalog> { shapes: &'c S }  -- names and kinds from operators' `shape` (the cut's one shape rule), words carried by name
types.rs      StepColumns(Vec<TypedColumn>); TypedColumn { name: ColumnName, kind: CellKind, words: ColumnWords }; ColumnWords::{Open, Closed { owner: RelationName, words: Vocabulary }};
              StepLocality::{PerFile, AfterFiles} (main's `scope_of`, planning/service.rs, which the cut also starts from); WrittenStep::{Select(&Select), Call(&Call)}; ContractSide::{Input(&FragmentInput), Output(&FragmentProgram)}
errors.rs     TypedFault (rows 1-13, 16-18, 21, 24-25, 27-33, texts verbatim), ArgumentFault (25 texts verbatim); impl From<(QueryOrigin, TypedFault)> for CheckError (today's `unresolved`)
```
`StepColumns` is stored beside each numbered step, so a step shared by rules or a repeated fragment instance is typed once (`numbering`,
`instances`). `CellKind` must keep relations' `Debug` ("Node"): row 16 prints it.
**Callers.** validate: the `Deferred` branch goes; one arm `PlanError::Refused(e) -> ValidateError::Refused { error: e.into() }`; `steps` is
`JudgedQuery.steps`. SDK `query run` (`query/run/schemas.rs:16-37`): `check` then `judge`; headings from `JudgedQuery.headings`; a refusal printed
`RefusedQuery::from(e).to_string()` as today. Lint: a rule `lower` refuses by type is `UnplannedRule { reason: PlanError::Refused(..) }`.
## 3. Against the frozen oracles (counted from the files; nothing run)
**validate_contract.rs (31 rows: 28 refusal rows + 2 accepted + the kind test).** Front, untouched code path, byte-identical (10): `project` needs
`from`, fragment has no input `n`, no operation, no parameter, no step `zzz`, parameter has a wrong value, relation input must name a relation,
step declared twice, Syntax, UnknownRelation. Moved to plan, byte-identical when the port is faithful (18): PYI017 ExpectedNames, antijoin
MatchingKeys, PLE2502 ExpectedName, axis ExpectedDirection, union SameColumns, extend NumbersAndParametersOnly, spans-alone key, eslint
FragmentContract (`expected column id of type node, found zzz of type Node`), no column `zzz`, no column `a negative control ...`, no parameter type
`set<>` (now ryoql's front), no side `r`, source-matches extra argument, source-matches per-file, side `r` has no column, group-min order, matches
not text, cannot compare. The kind row and both accepted rows: unchanged (steps were plan's already; SIM201's deferral is no longer made).
**oracle-span.tsv (43,250 answers, the latest capture).** Front 30,543: unchanged. Older lowering 9,194: identical when the port is faithful
(UnknownColumn 6,642, UnknownSide 2,050, BadArgument 266, FragmentContract 166, KindMismatch 32, SourceMatchesArgument 24, UnknownParameterType 6,
NotText 2, OrderNotNumber 2, CrossFileSourceMatches 2, CrossFileSpanKey 2). Plan 20 (`unplanned query ..` at byte 0): validate decision 2's change,
not this design's. Accepted 3,493: of them 1,371, plus 13 of the plan rows, are queries the old checks stop at a computed column (the 1,384
"a select here keeps only" rows of oracle-old.tsv): their 690 base rows must stay OK; their 694 mutant rows are decision A.
**The 45 frozen `query run` answers (cli `query/run/command_test/frozen`).** All 45 pass the headings check first. Headings printed from the
old lowering, now `JudgedQuery.headings` (26: 00-03, 05, 09-29); old refusal printed as its message (3: 30-32, UnknownSideColumn, now
`PlanError::Refused`); run failures after an accepted check (11: 06, 08, 36-44); front syntax (3: 33-35); clap (2: 04, 07). All byte-identical by
design; the 26 heading answers are the proof that typing gives columns in the old order.
**Answers that change (named).** (1) Decision A's up to 694 mutant rows (+13): a fault after a computed column is refused where today the old
checks stopped and the plan accepted or refused at byte 0. (2) Validate with observations: `steps` is plan's count, not the old lowering's (no
oracle row; the Ruff authored-queries test asserts acceptance only). (3) Validate with observations and a computed column: refused today, accepted.
(4) `query run` of a select keeping a computed column: refused today (`Deferred` -> refusal), runs. (5) A `not` condition: refused today
(NegatedCondition, 0 oracle rows), accepted. (6) A query with a plan-only fault in an earlier statement than a typed fault: the earlier wins
(today the typed one); none expected in single-token mutants; the regenerated oracle shows any. (7) Lint: a pack rule with a typed fault is refused
at load instead of running; every shipped rule passes validate today, so the twelve workloads keep their findings (the build gate checks it).
## 4. Deleted, moved, added
**Deleted** (tip, with tests / without): the 18 modules `Q/{assembling, calling, combining, comparing, idioms, iterating, joining, lowering,
planning, refusing, rendering, reshaping, resolving, rewriting, selecting, spanning, substituting, traversing}` **8,617 / 5,625** (20 tests, 85
case rows); `values/src/domain/{plans 711, written_rows 47, lineage 204}` **962**; typecheck `types.rs` (`Checked`, 18), `use_case.rs`'s `computed`
and the `Deferred` branch (52-59, 126-127, 157-160), `cases.rs:145`'s `lowering_builder`. Also gone with them: ryoql's edge to `ryo_language`
(`RenderContext`, rendering/service.rs:21 and plans/types.rs:374), so ryoql decision 1's "move RenderContext down" is no longer ryoql's.
**Moved, texts verbatim:** `LoweringError`'s 26 kept texts (UnknownParameterType's goes to ryoql) and `ArgumentFault`'s 25 (errors.rs) to plan `typing/errors.rs`; `unresolved` (typecheck
service.rs:32-85) to the `From` there; `check_fragment_inputs/output`, `check_relation_shape`, `MISSING_RETURNED_STEP` (assembling 170-280,
constants) to `inlined`; `scope_of` (planning) to `StepLocality`; `comparing::constants::article`; `plan_orders::OrderBound` (read by
`syntax/constants.rs:7`, 40 lines) to ryoql's vocabulary. UnknownParameterType to ryoql's parameter resolution.
**Added** (estimate, not counted): plan `typing` and the faults in `given`/`operators`/`filters`, 2,000-2,800 lines. Net about -3,850 to -4,650
without tests. Proof: the 85 old rows restated against `judge` where they assert a refusal, dropped where they assert an old `Operation`; one
`judge` row per table row above; the oracle generator (`zz_validate_oracle.rs`, `classify.py`) rerun, its diff only of the classes in section 3.
## 5. Decisions and conflicts for the owner
A. **The computed-column stop.** Recommend: type computed columns (function result kinds from operators) and keep checking; the old stop was the
deleted lowering's limit, not the query's. The other way keeps bytes by refusing nothing after the first computed column: a workaround.
B. **Owns lines conflict.** ryoql section 1 says ryoql owns "the typed checks"; plan section 1 says it does not own them. Under this design ryoql
owns syntax, parse and the front checks (names, links, declarations, parameter types); plan owns the checks that need an input's columns.
C. **Plan decision 2** sends reading a written call's arguments to operators, but operators sits below ryoql and cannot name `Call`; this design
keeps the one reading in plan (`given`), with its faults.
D. **Start-up.** `typing` now runs on the lint path too (one path). Gate: start-up no worse than build 139 beyond its noise floor (gate-outcome.md); if it fails, the fix is in typing's cost
(per numbered step, once), not a judge-only second path.
