// Compile probes of domain/plan: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_operators::{
    LogicalProgram, ParameterName, PlanConstant, PlanInput, PlanNodeId,
    RuleOrdinal, StepNumber,
};
use ryo_plan::expansion::types::Steps;
use ryo_plan::partition::interface::Partition;
use ryo_plan::partition::types::PartitionedRule;
use ryo_plan::passes::interface::Passes;
use ryo_plan::{
    BaseAlias, GivenBase, Lower, PackAlias, Plan, PlanError, PlanLoweringError, RuleContext, RuleCut,
    RuleId, RuleSlice, UnplannedLine, UnplannedPack, WorkerRule,
};
use ryo_relations::KindVocabularies;
use ryo_ryoql::CheckedQuery;
use ryo_operators::{OperatorCall, SelectedColumns, RowCondition};
use ryo_plan::{BindingNumber, BindingSlice};

/// Resolve each reached base through the planned rule index and the binding's supplied aliases (shared.rs:30,47-52).
fn reached_bases<'a>(plan: &'a Plan, binding: &'a WorkerRule)
    -> Vec<(&'a ryo_plan::PlanRelation, Option<&'a GivenBase>)> {
    let rule = &plan.rules[usize::from(plan.indices[&binding.rule])];
    let reached: std::collections::BTreeSet<_> = rule.steps.iter().filter_map(|call| match call {
        OperatorCall::Base(number) => Some(*number),
        _ => None,
    }).collect();
    reached.into_iter().map(|number| {
        let relation = &plan.relations[u32::from(number) as usize];
        let supplied = binding.given.iter().find(|base| base.relation == number);
        (relation, supplied)
    }).collect()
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
    let node = ryo_plan::lower::service::node(&slots, bindings[0].binding, local);
    assert_eq!(node, ryo_plan::lower::service::node(&slots, bindings[1].binding, local));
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

/// Review finding 2: a cut written outside the crate answers its value through `ryo_plan::partition::service::partitioned_rule` (mirrors
/// `pub fn partition(` @2a207464c:crates/ryo/crates/executor/src/finish/partition.rs:328), keeping each rule's answer.
struct FixedCut {
    asked: Arc<Mutex<HashMap<RuleOrdinal, u64>>>,
}

impl Partition for FixedCut {
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let mut asked = self.asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *asked.entry(rule).or_default() += 1;
        use ryo_plan::{BaseUse, RuleEmit};
        use ryo_operators::StepScope;
        let scopes: Vec<_> = ryo_plan::expansion::service::calls(steps).iter().enumerate().map(|(i, _)| {
            if ryo_plan::expansion::service::bases(steps, i.into()).iter().any(|base| match base {
                BaseUse::Catalog { scope, .. } => matches!(scope, ryo_relations::RowScope::Project),
                BaseUse::Hosted { file_columns, .. } => file_columns.is_empty(),
                BaseUse::Declared(_) => true,
                BaseUse::Observation(_) => false,
            }) { StepScope::CrossFile } else { StepScope::PerFile }
        }).collect();
        let cut = match ryo_plan::expansion::service::emit(steps, rule) {
            RuleEmit::Written(emit) if matches!(scopes[usize::from(emit.step)], StepScope::PerFile) => RuleCut::FileLocal,
            _ => RuleCut::ProjectOnly,
        };
        ryo_plan::partition::service::partitioned_rule(cut, RuleSlice::Unsliced, scopes)
    }
}

/// Finding 25 and L27. Construct, clone and display a typed producer refusal. Its alias is assigned once
/// (mirrors `let alias = format!("producer {index}");`
/// @2a207464c:crates/ryo/crates/executor/src/lower.rs:100 and
/// `let reasons: Vec<_> = plan.unplanned.iter().map(|u| format!("unplanned {} {}", u.rule.0, u.reason.0)).collect();`
/// @2a207464c:crates/ryo/crates/executor/src/lower.rs:215).
fn worded(reason: PlanLoweringError) -> (PlanError, String) {
    let line = UnplannedLine { alias: PackAlias::from(String::from("producer 0")), reason };
    let refusal = PlanError::UnplannedPack(UnplannedPack { lines: vec![line.clone()] });
    let text = refusal.to_string();
    (refusal.clone(), text)
}

/// Review finding 9 and ledger L26: a rule's parameters keyed by `RuleId`, then `ParameterName`, inserted and read
/// back (mirrors `context.parameters.insert(alias.as_str().into(), (*parameters).clone());`
/// @2a207464c:crates/ryo/crates/executor/src/lower.rs:137): both keys order.
fn parameters(rule: RuleId, name: ParameterName, value: PlanConstant) -> RuleContext {
    let parameters = BTreeMap::from([(rule, BTreeMap::from([(name, value)]))]);
    RuleContext { parameters, tables: Vec::new(), observations: Vec::new() }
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
    if matches!(ryo_plan::expansion::service::emitted(steps, index), ryo_tree::Presence::Present) || ryo_plan::expansion::service::readers(steps, index).len() != 1 { return }
    if let OperatorCall::Select(select) = &ryo_plan::expansion::service::calls(steps)[usize::from(index)] {
        if let (SelectedColumns::Items(items), RowCondition::Tested(test)) = (&select.columns, &select.condition) {
            if ryo_operators::operator_catalog::service::items(items).iter().any(|i| &i.value == ryo_operators::compare::service::expression(test)) {
                let inputs = ryo_operators::StepInputs(select.sources.iter().map(|s| s.step).collect());
                let mut next = select.clone();
                next.probe = ryo_operators::ProbeMark::Unmarked;
                ryo_plan::expansion::service::replace(steps, index, OperatorCall::Select(next), inputs);
            }
        }
    }
}

/// Findings 4, 27. Install the computed crossing shape and subject in the logical graph
/// (finish/partition.rs:189-191 and finish/subject_scope.rs:108-111).
fn frontier(
    crossing: &ryo_plan::Crossing, rule: RuleOrdinal, position: usize, call: &OperatorCall,
) {
    let place = || PlanInput::Frontier(ryo_operators::FrontierPlace { rule, input: position.into() });
    let inputs = [place()];
    let mut program = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut program, place(), crossing.shape.clone());
    let node = ryo_operators::prepare::service::node(&mut program, ryo_operators::LogicalNode {
        call, inputs: ryo_operators::PlanInputList(&inputs), scope: ryo_operators::StepScope::CrossFile,
    });
    match &crossing.subject {
        ryo_operators::SubjectScope::AdmittedBy(column) => {
            ryo_operators::prepare::service::subject(&mut program, node, ryo_operators::SubjectScope::AdmittedBy(*column));
        }
        ryo_operators::SubjectScope::AllRows => ryo_operators::prepare::service::subject(&mut program, node, ryo_operators::SubjectScope::AllRows),
    }
}

/// Resolve the written subject against its projected output at load (finish/subject_scope.rs:108-111).
/// Both logical graphs use the retained position on their own mapped node, even without a frontier.
fn emit_subject(
    shape: &ryo_table::Shape, subject: ryo_plan::EmitSubject, step: StepNumber, key: Vec<ryo_table::ColumnName>,
    attempted_index: u32, single: &mut LogicalProgram<'_>, single_node: PlanNodeId,
    merged: &mut LogicalProgram<'_>, merged_node: PlanNodeId,
) -> Result<ryo_plan::PlanEmit, ryo_table::TableError> {
    let subject_column = ryo_table::table::service::column_number(shape, subject.as_ref().into())?;
    let emit = ryo_plan::PlanEmit { step, subject, key, subject_column };
    ryo_operators::prepare::service::emit(single, 0u32.into(), single_node, emit.subject_column);
    ryo_operators::prepare::service::emit(merged, attempted_index.into(), merged_node, emit.subject_column);
    Ok(emit)
}

/// Preserve the checked error and its attribution when plan returns a located refusal (comparing/service.rs:357-372).
fn located_refusal(origin: ryo_ryoql::QueryOrigin, error: ryo_ryoql::CheckError) -> PlanError {
    PlanError::Refused(ryo_ryoql::CheckError::Located { origin, error: Box::new(error) })
}

/// Finding 7. The factory takes the diagnostic services at their composition seam (comparing/service.rs:357-372).
fn factory<E: ryo_plan::lower::service::LowerEnv>(
    compare: E::Compare, catalog: E::Catalog, description: E::Description, terms: E::Terms,
    operators: E::Operators, passes: E::Passes, partition: E::Partition, kit: E::Instruments,
) -> impl Lower {
    ryo_plan::LowerService::<E>::new(compare, catalog, description, terms, operators, passes, partition, kit)
}

/// Findings 3, 30. Propagate the failing lookup shape and format the public rule-id error (schemas.rs:15-17).
fn errors(name: ryo_table::ColumnName, shape: ryo_table::Shape, step: StepNumber, origin: ryo_ryoql::Attribution,
    span: ryo_ryoql::QuerySpan) -> (PlanError, String) {
    let blank: &dyn std::error::Error = &ryo_plan::RuleIdSchemaError::Blank;
    (PlanError::Admission { step, origin, span, fault: ryo_operators::OperatorFault::NoColumnNamed { name, shape } }, blank.to_string())
}

/// Local observers share the event log across all services configured by one test.
#[derive(Clone, Default)]
struct LocalMeter(Arc<Mutex<Vec<LocalEvent>>>);
/// Preserve point identity and row counts for the recording assertions.
#[derive(PartialEq, Debug)]
enum LocalEvent {
    /// Marks entry before the service does its work.
    Enter(instrumentation::PointName),
    /// Carries the matching start and the actual rows at exit.
    Leave(instrumentation::PointName, Vec<instrumentation::MeasurementCount>),
    /// Records the decision at the point that made it.
    Outcome(instrumentation::PointName, instrumentation::OutcomeName),
}
impl instrumentation::Instruments for LocalMeter {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        self.0.lock().unwrap().push(LocalEvent::Enter(point));
        point
    }
    fn leave(&self, point: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        self.0.lock().unwrap().push(LocalEvent::Leave(point, counts.to_vec()));
    }
    fn outcome(&self, point: Self::Start, name: instrumentation::OutcomeName) {
        self.0.lock().unwrap().push(LocalEvent::Outcome(point, name));
    }
}

/// Exercise the assembled service with the local kit, then inspect both ends of the real lower call.
fn points<L: Lower>(make: impl FnOnce(LocalMeter) -> L, request: ryo_plan::LowerRequest<'_>) {
    let kit = LocalMeter::default();
    let lower = make(kit.clone());
    let _plan = lower.lower(request);
    let point = instrumentation::point_literal(b"plan.lower");
    let log = kit.0.lock().unwrap();
    assert_eq!(log.iter().filter(|event| **event == LocalEvent::Enter(point)).count(), 1);
    assert_eq!(log.iter().filter(|event| matches!(event, LocalEvent::Leave(p, _) if *p == point)).count(), 1);
}

/// Plan reports the unmatched kind through its own judge result.
fn refused_kind(lower: &impl Lower, query: &CheckedQuery, kinds: &KindVocabularies) -> bool {
    matches!(lower.judge(query, kinds), Err(PlanError::UnknownKind(_)))
}

/// Read each consumer's producers and own tables in original load numbering (expansion/service.rs:196).
fn observer_inputs<'p>(pack: &'p ryo_plan::PackPrograms, i: usize, output: &ryo_ryoql::ObservationName)
    -> (RuleOrdinal, &'p [ryo_plan::ContextTable], Vec<RuleOrdinal>) {
    let consumer = &pack.rules[i];
    let producers = consumer.context.observations.iter().filter(|obs| &obs.name == output)
        .flat_map(|obs| obs.producers.iter().map(|producer| producer.rule)).collect();
    (consumer.ordinal, &consumer.context.tables, producers)
}

/// Hand off the complete admission fault to the caller (replay/batch.rs:149-204).
fn admission(error: PlanError, report: impl FnOnce(StepNumber, ryo_ryoql::Attribution,
    ryo_ryoql::QuerySpan, ryo_operators::OperatorFault)) {
    if let PlanError::Admission { step, origin, span, fault } = error { report(step, origin, span, fault); }
}

/// A caller-side Lower supplies a mapped node without another lowering (shared.rs:42-53).
struct Fixture<L>(L);
impl<L: Lower> Lower for Fixture<L> {
    fn judge(&self, q: &CheckedQuery, kinds: &KindVocabularies) -> Result<ryo_plan::JudgedQuery, PlanError> {
        self.0.judge(q, kinds)
    }
    fn lower(&self, request: ryo_plan::LowerRequest<'_>) -> Plan { self.0.lower(request) }
    fn logical<T>(&self, plan: &Plan, rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, ryo_plan::StepNodes) -> T) -> T {
        let mut logical = ryo_operators::prepare::service::logical_program();
        let mut mappings = BTreeMap::new();
        for rule in rules {
            let planned = &plan.rules[usize::from(plan.indices[&rule.rule])];
            let mut nodes = Vec::with_capacity(planned.steps.len());
            for (call, scope) in planned.steps.iter().zip(&planned.scopes) {
                let node = ryo_operators::prepare::service::node(&mut logical, ryo_operators::LogicalNode {
                    call, scope: *scope, inputs: ryo_operators::PlanInputList(&[]),
                });
                nodes.push(node);
            }
            mappings.insert(rule.binding, nodes);
        }
        then(&logical, ryo_plan::lower::service::step_nodes(mappings))
    }
}

/// Exercise mark and cut on the two representative inputs supplied by the local bench (partition.rs:328).
fn bench_inputs(passes: &impl Passes, partition: &impl Partition, n: usize, inputs: [Steps; 2]) {
    for (size, mut steps) in [n, 4*n].into_iter().zip(inputs) {
        assert_eq!(ryo_plan::expansion::service::calls(&steps).len(), size);
        passes.mark(&mut steps);
        let _cut = partition.cut(&steps, 0u32.into());
    }
}

/// The step map retains the exact node supplied by Lower for a binding's first step.
fn mapped_node(binding: BindingNumber, node: PlanNodeId) {
    let mapping = ryo_plan::lower::service::step_nodes(BTreeMap::from([(binding, vec![node])]));
    assert_eq!(ryo_plan::lower::service::node(&mapping, binding, StepNumber::from(0usize)), node);
}

/// Compare the mark and the cut inputs for equal calls at different emit and host positions (batch.rs:164-202).
fn distinct_uses(a: &Steps, b: &Steps, rule: RuleOrdinal, i: StepNumber) {
    assert_eq!(ryo_plan::expansion::service::calls(a), ryo_plan::expansion::service::calls(b));
    assert!(!ryo_plan::expansion::service::readers(a, i).is_empty());
    assert!(matches!(ryo_plan::expansion::service::emitted(a, i), ryo_tree::Presence::Present));
    assert!(matches!(ryo_plan::expansion::service::emitted(b, i), ryo_tree::Presence::Absent));
    assert!(matches!(ryo_plan::expansion::service::emit(a, rule), ryo_plan::RuleEmit::Written(emit) if emit.step == i));
    assert!(ryo_plan::expansion::service::bases(a, i).iter().any(|base| matches!(base, ryo_plan::BaseUse::Hosted { file_columns, .. }
        if !file_columns.is_empty())));
    assert!(ryo_plan::expansion::service::bases(b, i).iter().any(|base| matches!(base, ryo_plan::BaseUse::Catalog {
        scope: ryo_relations::RowScope::Project, .. })));
}

/// Linking lends the shared declaration type; each accepted rule retains its ordinary scopes (batch.rs:164-202).
fn admitted<'a>(request: &ryo_plan::LowerRequest<'a>, planned: &'a ryo_plan::PlannedRule, step: StepNumber)
    -> (&'a [ryo_plan::DeclaredShape], ryo_operators::StepScope) {
    (request.declared, planned.scopes[usize::from(step)])
}
