// Compile probes of domain/plan: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_operators::{
    BoundObservationPlace, LogicalProgram, ParameterName, PlanConstant, PlanInput, PlanNodeId,
    RuleOrdinal, StepNumber, TreeForm, TreeInput,
};
use ryo_plan::expansion::steps::value::Steps;
use ryo_plan::partition::interface::Partition;
use ryo_plan::partition::partitioned_rule::value::PartitionedRule;
use ryo_plan::passes::interface::Passes;
use ryo_plan::{
    BaseAlias, GivenBase, Lower, PackAlias, Plan, PlanError, PlanLoweringError, RelationSource, RuleContext, RuleCut,
    RuleId, RuleSlice, UnplannedLine, UnplannedPack, WorkerRule,
};
use ryo_relations::{Catalog, KindVocabularies, TreeReading};
use ryo_ryoql::CheckedQuery;
use ryo_operators::{OperatorCall, SelectedColumns, RowCondition};
use ryo_plan::{BindingNumber, BindingSlice};

/// Findings 10, 15, 17, 23. Read only a binding's reached bases, with native schema ordinals and fallback
/// address (finish.rs:578-611); alias the actual operand before merging (shared.rs:30,47-52).
fn declare_inputs<C: Catalog>(catalog: &C, plan: &Plan, binding: &WorkerRule) {
    let Some(rule) = plan.rules.iter().find(|r| r.rule == binding.rule) else { return };
    let reached: std::collections::BTreeSet<_> = rule.steps.iter().filter_map(|call| match call {
        OperatorCall::Base(number) => Some(*number),
        _ => None,
    }).collect();
    let mut definitions = Vec::new();
    for number in reached {
        let relation = &plan.relations[u32::from(number) as usize];
        let given = binding.given.iter().find(|g| g.relation == number);
        let reading = match &relation.source {
            RelationSource::Catalog(id) => catalog.tree_reading(*id),
            _ => TreeReading::Filled,
        };
        let (form, schema): (_, &[&str]) = match reading {
            TreeReading::Nodes => (TreeForm::Elements, &["id","kind","text","file","span"]),
            TreeReading::Edges => (TreeForm::Edges, &["parent","child","ordinal","field","file"]),
            TreeReading::Places => (TreeForm::Places, &["id","file","span","start-line","end-line","start-byte",
                "end-byte","start-column","end-column"]),
            TreeReading::TokenLinks => (TreeForm::TokenLinks, &["source","target","link-kind","file","span"]),
            TreeReading::Filled => (TreeForm::Elements, &[]),
        };
        let columns: Vec<_> = relation.shape.columns().iter().filter_map(|col|
            schema.iter().position(|name| *name == col.name.0.as_ref()).map(|i| ryo_table::ColumnNumber::from(i as u32))
        ).collect();
        definitions.push((number, given, relation, form, columns, !schema.is_empty()));
    }
    let mut program = LogicalProgram::new();
    for (number, given, relation, form, columns, eligible) in &definitions {
        let input = if let Some(g) = given {
            PlanInput::Supplied((u32::from(g.alias) as usize).into())
        } else if *eligible {
            assert_eq!(columns.len(), relation.shape.columns().len());
            PlanInput::Tree(TreeInput { relation: *number, form: match form {
                TreeForm::Elements => TreeForm::Elements, TreeForm::Edges => TreeForm::Edges,
                TreeForm::Places => TreeForm::Places, TreeForm::TokenLinks => TreeForm::TokenLinks,
            }, columns })
        } else {
            match relation.source {
                RelationSource::Hosted(h) => PlanInput::Hosted(h),
                RelationSource::Observation(input) => PlanInput::Observation(BoundObservationPlace {
                    rule: binding.rule, input,
                }),
                _ => PlanInput::Relation(*number),
            }
        };
        program.input(input, relation.shape.clone());
    }
}

/// Findings 2, 16, 19, 24. Two instances of the same rule with a common supplied base map an actual local step
/// to the same node; the slots survive the callback (shared.rs:42-53).
fn bind_worker<L: Lower>(lower: &L, plan: &Plan) -> Option<PlanNodeId> {
    let rule = plan.rules.iter().find(|r| matches!(r.slice, RuleSlice::Sliced(_)))?;
    let (local, relation) = rule.steps.iter().enumerate().find_map(|(i, op)| match op {
        OperatorCall::Base(n) => Some((StepNumber::from(i), *n)), _ => None,
    })?;
    let binding = |id, slice| WorkerRule {
        binding: BindingNumber(ryo_table::Count::from(id)), slice, rule: rule.rule,
        given: vec![GivenBase { relation, alias: BaseAlias::from(0u32) }],
    };
    let bindings = [binding(0usize, BindingSlice::Ordinary), binding(1usize, BindingSlice::FileSlice)];
    let slots = lower.logical(plan, &bindings, |_, slots| slots);
    let node = slots.node(bindings[0].binding, local);
    assert_eq!(node, slots.node(bindings[1].binding, local));
    Some(node)
}

/// Review finding 2 (an implementer outside the crate): passes that keep a shared tally across workers (mirrors
/// `pub fn mark_through(plan: &mut FinishPlan, stage: PlanningStage) {`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/plan_lowering/service.rs:32): `Send + Sync` with a `Mutex`.
struct TallyPasses {
    packs: Arc<Mutex<HashMap<&'static str, u64>>>,
}

impl Passes for TallyPasses {
    fn mark(&self, _steps: &mut Steps) {
        let mut packs = self.packs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *packs.entry("marked").or_default() += 1;
    }
}

/// Review finding 2: a cut written outside the crate answers its value through `PartitionedRule::new` (mirrors
/// `pub fn partition(` @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:328), keeping each rule's answer.
struct FixedCut {
    asked: Arc<Mutex<HashMap<RuleOrdinal, u64>>>,
}

impl Partition for FixedCut {
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let mut asked = self.asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *asked.entry(rule).or_default() += 1;
        let terminal = steps.calls().iter().enumerate().any(|(i, call)| {
            let index = StepNumber::from(i);
            matches!(call, OperatorCall::Select(_)) && steps.readers(index).is_empty()
                && !steps.shape(index).columns().is_empty()
        });
        let cut = if terminal { RuleCut::FileLocal } else { RuleCut::ProjectOnly };
        PartitionedRule::new(cut, RuleSlice::Unsliced)
    }
}

/// Finding 25 and L27. Construct, clone and display a typed producer refusal. Its alias is assigned once
/// (mirrors `let alias = format!("producer {index}");`
/// @2a207464c:crates/ryo/crates/executor/src/lower.rs:100 and
/// `let reasons: Vec<_> = plan.unplanned.iter().map(|u| format!("unplanned {} {}", u.rule.0, u.reason.0)).collect();`
/// @2a207464c:crates/ryo/crates/executor/src/lower.rs:215).
fn worded(reason: PlanLoweringError) -> (PlanError, String) {
    let line = UnplannedLine { alias: PackAlias("producer 0".into()), reason };
    let refusal = PlanError::UnplannedPack(UnplannedPack { lines: vec![line.clone()] });
    let text = refusal.to_string();
    (refusal.clone(), text)
}

/// Review finding 9 and ledger L26: a rule's parameters keyed by `RuleId`, then `ParameterName`, inserted and read
/// back (mirrors `context.parameters.insert(alias.as_str().into(), (*parameters).clone());`
/// @2a207464c:crates/ryo/crates/executor/src/lower.rs:137): both keys order.
fn parameters(rule: RuleId, name: ParameterName, value: PlanConstant) -> RuleContext {
    let _: std::collections::BTreeMap<ryo_operators::ParameterName, u8> = Default::default();
    let mut parameters: BTreeMap<RuleId, BTreeMap<ParameterName, PlanConstant>> = BTreeMap::new();
    parameters.entry(rule).or_default().insert(name.clone(), value);
    let found = parameters.values().any(|given| given.contains_key(&name));
    RuleContext { parameters: if found { parameters } else { BTreeMap::new() }, tables: Vec::new(), observations: Vec::new() }
}

/// Review coverage 2 (`Send` and `Sync`): `judge` is called from another thread through a shared reference (mirrors
/// `pub(super) fn lowered_plan(root: WrittenProgram, modules: ParsedModules) -> Result<(FinishPlan, usize), String> {`
/// @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/keeper.rs:30).
fn judge_elsewhere<L: Lower>(lower: &L, query: &CheckedQuery, kinds: &KindVocabularies) -> bool {
    std::thread::scope(|scope| scope.spawn(|| lower.judge(query, kinds).is_ok()).join().unwrap_or(false))
}

/// Findings 1, 6, 21. Read a select and its reader, replacing only a filtered probe mark
/// with the original inputs (plan_lowering/pushdown.rs:25-34,65,92).
fn unmark(steps: &mut Steps, index: StepNumber) {
    if steps.readers(index).len() != 1 { return }
    if let OperatorCall::Select(select) = &steps.calls()[usize::from(index)] {
        if let (SelectedColumns::Items(items), RowCondition::Tested(test)) = (&select.columns, &select.condition) {
            if items.items().iter().any(|i| &i.value == test.expression()) {
                let inputs = ryo_operators::StepInputs(select.sources.iter().map(|s| s.step).collect());
                let mut next = select.clone();
                next.probe = ryo_operators::ProbeMark::Unmarked;
                steps.replace(index, OperatorCall::Select(next), inputs);
            }
        }
    }
}

/// Findings 4, 27. Install the computed crossing shape and subject, then inspect the prepared scope
/// (finish/partition.rs:189-191 and finish/subject_scope.rs:108-111).
fn frontier(
    crossing: &ryo_plan::Crossing, rule: RuleOrdinal, position: usize, call: &OperatorCall,
    prepare: &impl ryo_operators::Prepare, symbols: &mut impl ryo_symbols::Intern,
) -> Result<ryo_operators::SubjectScope, ryo_operators::OperatorFault> {
    let place = || PlanInput::Frontier(ryo_operators::FrontierPlace { rule, input: position.into() });
    let inputs = [place()];
    let mut program = LogicalProgram::new();
    program.input(place(), crossing.shape.clone());
    let node = program.node(ryo_operators::LogicalNode {
        call, inputs: ryo_operators::PlanInputList(&inputs), scope: ryo_operators::StepScope::CrossFile,
    });
    match &crossing.subject {
        ryo_operators::SubjectScope::AdmittedBy(column) => {
            program.subject(node, ryo_operators::SubjectScope::AdmittedBy(*column));
        }
        ryo_operators::SubjectScope::AllRows => program.subject(node, ryo_operators::SubjectScope::AllRows),
    }
    Ok(prepare.prepare(&program, symbols)?.subject_scope(node))
}

/// Resolve the written subject against its projected output at load (finish/subject_scope.rs:108-111).
/// Both logical graphs use the retained position on their own mapped node, even without a frontier.
fn emit_subject(
    shape: &ryo_table::Shape, subject: ryo_plan::EmitSubject, step: StepNumber, key: Vec<ryo_table::ColumnName>,
    rule: RuleOrdinal, single: &mut LogicalProgram<'_>, single_node: PlanNodeId,
    merged: &mut LogicalProgram<'_>, merged_node: PlanNodeId,
) -> Result<ryo_plan::PlanEmit, ryo_table::TableError> {
    let subject_column = shape.column_number(subject.0.as_ref().into())?;
    let emit = ryo_plan::PlanEmit { step, subject, key, subject_column };
    single.emit(rule, single_node, emit.subject_column);
    merged.emit(rule, merged_node, emit.subject_column);
    Ok(emit)
}

/// Findings 7, 18. Render a closed-word refusal using the column's vocabulary and owner (comparing/service.rs:357-372).
fn closed_word(
    description: &impl ryo_relations::Description, terms: &impl ryo_relations::Terms, column: ryo_relations::Column,
    alias: &str, word: &str, origin: ryo_ryoql::QueryOrigin,
) -> Option<PlanError> {
    let ryo_relations::Vocabulary::Closed(block) = description.vocabulary_of(column) else { return None };
    let words: Vec<&str> = terms.words_of(block).into_iter().map(Into::into).collect();
    if words.contains(&word) { return None }
    let owner: &str = terms.owner_of(block).into();
    let article = if alias.starts_with(['a','e','i','o','u']) { "an" } else { "a" };
    let message = format!("`{word}` is not {article} {alias} of {owner}; the {alias}s are {}", words.join(", "));
    let error = ryo_ryoql::CheckError::Type { span: origin.span.clone(), message: message.into() };
    Some(PlanError::Refused(ryo_ryoql::CheckError::Located { origin, error: Box::new(error) }))
}

/// Finding 7. The factory takes the diagnostic services at their composition seam (comparing/service.rs:357-372).
fn factory<E: ryo_plan::lower::service::LowerEnv>(
    compare: E::Compare, catalog: E::Catalog, description: E::Description, terms: E::Terms,
    operators: E::Operators, passes: E::Passes, partition: E::Partition, kit: E::Instruments,
) -> impl Lower {
    ryo_plan::LowerService::<E>::new(compare, catalog, description, terms, operators, passes, partition, kit)
}

/// Findings 3, 30. Propagate the failing lookup shape and format the public rule-id error (schemas.rs:15-17).
fn errors(name: ryo_table::ColumnName, shape: ryo_table::Shape) -> (PlanError, String) {
    let blank: &dyn std::error::Error = &ryo_plan::RuleIdSchemaError::Blank;
    (PlanError::Admission(ryo_operators::OperatorFault::NoColumnNamed { name, shape }), blank.to_string())
}

/// M1.3/5. Assert the actual recorded load point through the root fixture entry (lower.rs:175).
fn points(kit: &ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments) {
    const LOWER: ryo_measure::PointName = ryo_measure::PointName::literal(b"plan.lower");
    ryo_measure::reports_every_point(&kit.events(), &[LOWER]);
}

/// M1.53/55/56. Use retained fragment identities, original named schemas and ordered parameter and observation keys
/// in a checked query (typecheck/use_case.rs:120-148).
fn query_inputs<C: ryo_ryoql::Check>(check: &C, query: &CheckedQuery, obs: ryo_ryoql::ObservationName,
    param: ryo_ryoql::WrittenParameter) -> (ryo_ryoql::QuerySummary, Vec<ryo_table::Shape>) {
    let fragments: ryo_ryoql::ParsedModules = query.modules.fragments().clone().into();
    assert_eq!(fragments.fragments().len(), query.modules.fragments().len());
    let names = std::collections::BTreeSet::from([obs.clone(), obs]);
    let params = std::collections::BTreeSet::from([param.clone(), param]);
    assert_eq!(names.len(), params.len());
    (check.summary(query), query.named.iter().map(|input| input.columns.clone().into()).collect())
}

/// M1.6/8/25. Round-trip a diagnostic coordinate and node address, retaining the same linked kinds (kinds.rs:11-31).
fn ordinals(raw: u32, kinds: &KindVocabularies) -> (u32, u32, KindVocabularies) {
    (ryo_table::Half::from(raw).into(), PlanNodeId::from(raw).into(), kinds.clone())
}

/// Findings 5 and 31. Check only syntax-node vocabulary. An invalid matcher names no kind
/// (kind_check/service.rs:13,74-129). None represents an exact comparison in this private probe.
fn asks_kind(catalog: &impl Catalog, compare: &impl ryo_operators::Compare, relation: ryo_relations::Relation,
    word: &str, pattern: Option<ryo_operators::Function>, kinds: &KindVocabularies) -> bool {
    if !matches!(catalog.tree_reading(relation), TreeReading::Nodes) { return true }
    let mut all = kinds.0.iter().flat_map(|v| v.kinds.iter());
    match pattern {
        None => all.any(|kind| kind.0.as_ref() == word),
        Some(function) => compare.bind(function, word.as_bytes().into()).is_ok_and(|bound|
            all.any(|kind| matches!(bound.holds(kind.0.as_bytes().into()), ryo_operators::PredicateOutcome::Holds))
        ),
    }
}
