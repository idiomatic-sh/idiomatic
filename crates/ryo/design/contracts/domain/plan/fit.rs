// Compile probes of domain/plan: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_operators::{
    BoundObservationPlace, LogicalProgram, ParameterName, PlanConstant, PlanInput, PlanNodeId, RelationInput,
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
use ryo_tree::NodeColumn;

/// Review finding 4 and ledger L62, L21: `logical` declares every non-node input from `Plan.relations` alone, the tree
/// through `Catalog::tree_reading` (mirrors `pub fn native_of(run: &Run, rel: &str) -> Option<Native> {`
/// @2a207464c:crates/ryo/crates/executor/src/finish.rs:603 and `pub fn from_typed(plan: Arc<FinishPlan>) -> Plan {`
/// @2a207464c:crates/ryo/crates/executor/src/finish/plan_load.rs:51): each `PlanRelation` carries its source and shape.
fn declare_inputs<'p, C: Catalog>(
    catalog: &C,
    plan: &'p Plan,
    rule: RuleOrdinal,
    tree: &'p [NodeColumn],
    program: &mut LogicalProgram<'p>,
) {
    for (at, relation) in plan.relations.iter().enumerate() {
        let number = RelationInput(u32::try_from(at).unwrap_or(u32::MAX));
        let input = match &relation.source {
            RelationSource::Catalog(read) => match catalog.tree_reading(*read) {
                TreeReading::Filled => PlanInput::Relation(number),
                TreeReading::Edges => PlanInput::Tree(TreeInput { relation: number, form: TreeForm::Edges, columns: tree }),
                TreeReading::Nodes | TreeReading::Places | TreeReading::TokenLinks => {
                    PlanInput::Tree(TreeInput { relation: number, form: TreeForm::Elements, columns: tree })
                }
            },
            RelationSource::Declared => PlanInput::Relation(number),
            RelationSource::Hosted(hosted) => PlanInput::Hosted(*hosted),
            RelationSource::Observation(input) => PlanInput::Observation(BoundObservationPlace { rule, input: *input }),
        };
        program.input(input, relation.shape.clone());
    }
}

/// Review finding 5: the per-worker merge is called with each rule's base aliases from its binding and answers each
/// rule step's node (mirrors `let slot = self.steps.append(step, slots);`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:52): the caller holds `Lower` as a generic.
fn bind_worker<L: Lower>(lower: &L, plan: &Plan, rule: RuleOrdinal) -> PlanNodeId {
    let rules = [WorkerRule { rule, given: vec![GivenBase { relation: RelationInput(0), alias: BaseAlias(0) }] }];
    lower.logical(plan, &rules, |program, nodes| {
        let first = nodes.node(rule, StepNumber(0));
        if program.nodes().is_empty() { first } else { nodes.node(rule, StepNumber(program.nodes().len() - 1)) }
    })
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
    fn cut(&self, _steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let mut asked = self.asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *asked.entry(rule).or_default() += 1;
        PartitionedRule::new(RuleCut::FileLocal, RuleSlice::Unsliced)
    }
}

/// Ledger L27 and review finding 8: a refusal is cloned and printed; an observing rule's pack refusal prints one line
/// per unplanned rule of its pack, producers aliased (mirrors `let alias = format!("producer {index}");`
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
