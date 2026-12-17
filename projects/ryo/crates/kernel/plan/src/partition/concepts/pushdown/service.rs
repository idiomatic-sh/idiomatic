//! Cut-boundary single-source selection pushdown from `Wide` multi-source selects into `Local` filters.

use crate::expansion::concepts::state::interface::StateServicePort;
use crate::partition::concepts::columns::types::ResolvedColumn;
use crate::partition::concepts::origin::interface::OriginServicePort;
use ryo_relations::catalog::types::NodeExtent;

use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::PushdownServicePort;
use crate::expansion::concepts::state::types::StepRemap;
use crate::expansion::types::PlanEmit;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::{Steps, StepsInner};
use crate::partition::concepts::anchors::types::AnchorMode;

use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::locality::interface::LocalityServicePort;

use crate::partition::concepts::pushdown::types::{
    AliasDistinctness, ConjunctPartition, ConjunctScope, CutPushdownTotality, PushdownConfig,
    PushedFilter, SelectPushdownPlan, SlotPushdown, StepOrdering,
};
use crate::partition::constants::PUSHED_SOURCE_ALIAS;
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

/// Push predicates across the file boundary before partitioning a rule.
#[derive(Debug)]
pub(super) struct PushdownService<I, Policy, ColumnsOps, OriginOps, State> {
    /// Apply the selected step mapping.
    state: State,
    /// Selected columns operations.
    columns: ColumnsOps,
    /// Selected origin operations.
    origin: OriginOps,

    /// Determine which sources are local before rewriting the cut.
    locality: Policy,
    /// Shared with the lowering service.
    instruments: I,
}

impl<
    State: StateServicePort,
    ColumnsOps: ColumnsServicePort,
    OriginOps: OriginServicePort,
    I: Instruments,
    Policy: LocalityServicePort,
> PushdownService<I, Policy, ColumnsOps, OriginOps, State>
{
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(
        state: State,
        columns: ColumnsOps,
        origin: OriginOps,
        instruments: I,
        locality: Policy,
    ) -> Self {
        Self {
            state,
            columns,
            origin,
            locality,
            instruments,
        }
    }
    /// Rebuild `steps` and `rule_emit` in topological order with pushed `Local` selects inserted.
    fn rebuild_pushed_steps(
        &self,
        steps: &mut Steps,
        rule_emit: &mut RuleEmit,
        config: &PushdownConfig,
        plans: Vec<Option<SelectPushdownPlan>>,
    ) {
        let old_len = steps[..].len();
        let capacity = old_len + plans.len();
        let mut rebuilt = RebuiltSteps {
            calls: Vec::with_capacity(capacity),
            inputs: Vec::with_capacity(capacity),
            shapes: Vec::with_capacity(capacity),
            bases: Vec::with_capacity(capacity),
            emitted: Vec::with_capacity(capacity),
            pushed_cache: FxHashMap::default(),
        };
        let mut old_to_new = Vec::with_capacity(old_len);

        for (old_idx, maybe_plan) in plans.into_iter().enumerate() {
            let Some(old_call) = steps.as_ref().calls.get(old_idx) else {
                continue;
            };
            let mut mapped_call = self
                .state
                .remap_call(old_call, StepRemap::Rebuilt(&old_to_new));
            let rewritten_inputs = if let Some(plan) = maybe_plan
                && let OperatorCall::Select(select) = &mut mapped_call
            {
                self.apply_select_pushdown(steps, select, plan, config, &mut rebuilt)
            } else {
                None
            };
            let new_step = StepNumber::from(rebuilt.calls.len());
            old_to_new.push(new_step);
            let step_ins = rewritten_inputs.unwrap_or_else(|| {
                steps
                    .as_ref()
                    .inputs
                    .get(old_idx)
                    .map_or_else(Vec::new, |ins| {
                        ins.iter()
                            .map(|&src| lookup_remapped(&old_to_new, src))
                            .collect()
                    })
            });
            rebuilt.calls.push(mapped_call);
            rebuilt.inputs.push(step_ins);
            rebuilt
                .shapes
                .push(steps[StepNumber::from(old_idx)].clone());
            rebuilt.bases.push(
                steps
                    .as_ref()
                    .bases
                    .get(old_idx)
                    .cloned()
                    .unwrap_or_default(),
            );
            rebuilt.emitted.push(
                steps
                    .as_ref()
                    .emitted
                    .get(old_idx)
                    .copied()
                    .unwrap_or(Presence::Absent),
            );
        }

        finalize_rebuilt_steps(steps, rule_emit, &old_to_new, rebuilt);
    }
    /// Insert pushed filter steps for `select`, rewire its source slots, and return its new inputs.
    fn apply_select_pushdown(
        &self,
        steps: &Steps,
        select: &mut SelectArguments,
        plan: SelectPushdownPlan,
        config: &PushdownConfig,
        rebuilt: &mut RebuiltSteps,
    ) -> Option<Vec<StepNumber>> {
        if !plan
            .slots
            .iter()
            .all(|slot_plan| usize::from(slot_plan.slot) < select.sources.len())
        {
            return None;
        }
        for slot_plan in plan.slots {
            let slot_idx = usize::from(slot_plan.slot);
            let src_entry = select.sources.get_mut(slot_idx)?;
            let PushedFilter {
                call: pushed_args,
                shape: pushed_shape,
            } = self.build_pushed_select(steps, src_entry.step, &slot_plan, config);
            let filtered_step = if let Some(&cached) = rebuilt.pushed_cache.get(&pushed_args) {
                cached
            } else {
                let step_id = StepNumber::from(rebuilt.calls.len());
                let _prev = rebuilt.pushed_cache.insert(pushed_args.clone(), step_id);
                rebuilt.inputs.push(vec![src_entry.step]);
                rebuilt.calls.push(OperatorCall::Select(pushed_args));
                rebuilt.shapes.push(pushed_shape);
                rebuilt.bases.push(Vec::new());
                rebuilt.emitted.push(Presence::Absent);
                step_id
            };
            src_entry.step = filtered_step;
        }
        select.condition = match fold_and(plan.kept_cond) {
            Some(expr) => RowCondition::Tested(expr.into()),
            None => RowCondition::Every,
        };
        if matches!(select.probe, ProbeMark::Filtered(_)) {
            select.probe = match fold_and(plan.kept_probe) {
                Some(expr) => ProbeMark::Filtered(Box::new(expr)),
                None => ProbeMark::Unmarked,
            };
        }
        Some(select.sources.iter().map(|src| src.step).collect())
    }
    /// Build the pushed single-source `SelectArguments` preserving every column of `old_step`'s shape.
    fn build_pushed_select(
        &self,
        steps: &Steps,
        new_src_step: StepNumber,
        slot_plan: &SlotPushdown,
        config: &PushdownConfig,
    ) -> PushedFilter {
        let src_shape = &steps[slot_plan.old_step];
        let src_cols = self.columns.shape_columns(src_shape);
        let items: Vec<SelectItem> = src_cols
            .iter()
            .map(|col| SelectItem {
                name: col.name.clone(),
                value: PlanExpression::Column(ExpressionColumn {
                    column: col.name.clone(),
                    alias: config.canon_alias.clone(),
                }),
            })
            .collect();
        let condition = match fold_and(slot_plan.predicates.clone()) {
            Some(expr) => RowCondition::Tested(expr.into()),
            None => RowCondition::Every,
        };
        let call = SelectArguments {
            sources: vec![SelectSource {
                step: new_src_step,
                alias: config.canon_alias.clone(),
            }],
            columns: SelectedColumns::Items(items.into()),
            condition,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        };
        PushedFilter {
            call,
            shape: src_shape.clone(),
        }
    }
    /// Inspect one `Wide` `Select` and factor any total single-source conjuncts targeting `Local` sources.
    fn plan_select_pushdown(
        &self,
        steps: &Steps,
        local: &[Locality],
        select: &SelectArguments,
    ) -> Option<SelectPushdownPlan> {
        if select.sources.len() < 2_usize
            || select.count != CountMark::Unmarked
            || written_alias_distinctness(select) != AliasDistinctness::Distinct
            || self.select_is_pushdown_total(steps, select) != CutPushdownTotality::Total
        {
            return None;
        }
        let canon_alias = SourceAlias::Written(AliasName::from(PUSHED_SOURCE_ALIAS.to_owned()));
        let mut pushed_by_slot: Vec<Vec<PlanExpression>> = vec![Vec::new(); select.sources.len()];
        let mut kept_cond = Vec::new();
        for term in self.columns.flattened_condition(&select.condition) {
            self.partition_conjunct(
                steps,
                local,
                select,
                term,
                &canon_alias,
                ConjunctPartition {
                    pushed_by_slot: &mut pushed_by_slot,
                    kept: &mut kept_cond,
                },
            );
        }
        let mut kept_probe = Vec::new();
        if let ProbeMark::Filtered(extra) = &select.probe {
            for term in flatten_expr_and(extra) {
                self.partition_conjunct(
                    steps,
                    local,
                    select,
                    term,
                    &canon_alias,
                    ConjunctPartition {
                        pushed_by_slot: &mut pushed_by_slot,
                        kept: &mut kept_probe,
                    },
                );
            }
        }
        if pushed_by_slot.iter().all(Vec::is_empty) {
            return None;
        }
        let mut slots = Vec::new();
        for (slot_idx, predicates) in pushed_by_slot.into_iter().enumerate() {
            if predicates.is_empty() {
                continue;
            }
            let Some(src) = select.sources.get(slot_idx) else {
                continue;
            };
            slots.push(SlotPushdown {
                slot: Count::from(slot_idx),
                old_step: src.step,
                predicates,
            });
        }
        Some(SelectPushdownPlan {
            slots,
            kept_cond,
            kept_probe,
        })
    }
    /// Route one top-level conjunct either into `pushed_by_slot[slot]` or into `kept`.
    fn partition_conjunct(
        &self,
        steps: &Steps,
        local: &[Locality],
        select: &SelectArguments,
        term: &PlanExpression,
        canon_alias: &SourceAlias,
        ConjunctPartition {
            pushed_by_slot,
            kept,
        }: ConjunctPartition<'_>,
    ) {
        if let ConjunctScope::Single(slot) = self.conjunct_source_slot(steps, select, term)
            && let Some(src) = select.sources.get(usize::from(slot))
            && self.columns.locality_at(local, src.step) == Locality::Local
            && Option::<NodeExtent>::from(self.origin.native_child_extent(steps, src.step))
                .is_none()
            && let Some(bucket) = pushed_by_slot.get_mut(usize::from(slot))
        {
            bucket.push(rewrite_expr_alias(term, canon_alias));
        } else {
            kept.push(term.clone());
        }
    }
    /// Classify whether `term` references columns from zero, one, or multiple source slots of `select`.
    fn conjunct_source_slot(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        term: &PlanExpression,
    ) -> ConjunctScope {
        let mut scope = ConjunctScope::Constant;
        let mut stack = vec![term];
        while let Some(node) = stack.pop() {
            match node {
                PlanExpression::Column(col_ref) => {
                    let Some(resolved) = Option::<ResolvedColumn>::from(
                        self.columns.resolve_select_column(steps, select, col_ref),
                    ) else {
                        return ConjunctScope::Unresolved;
                    };
                    scope = match scope {
                        ConjunctScope::Constant => ConjunctScope::Single(resolved.source),
                        ConjunctScope::Single(prev) if prev == resolved.source => {
                            ConjunctScope::Single(prev)
                        }
                        ConjunctScope::Single(_)
                        | ConjunctScope::Multi
                        | ConjunctScope::Unresolved => {
                            return ConjunctScope::Multi;
                        }
                    };
                }
                PlanExpression::List(items) => stack.extend(items),
                PlanExpression::Call(call) => stack.extend(&call.arguments),
                PlanExpression::Compare(cmp) => {
                    stack.push(&cmp.left);
                    stack.push(&cmp.right);
                }
                PlanExpression::And(pair)
                | PlanExpression::Or(pair)
                | PlanExpression::In(pair)
                | PlanExpression::NotIn(pair) => {
                    stack.push(&pair.left);
                    stack.push(&pair.right);
                }
                PlanExpression::Not(inner) => stack.push(inner),
                PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
            }
        }
        scope
    }
    /// Check that every expression in `select`'s condition, probe, and projection is total and resolvable.
    fn select_is_pushdown_total(
        &self,
        steps: &Steps,
        select: &SelectArguments,
    ) -> CutPushdownTotality {
        let cond_ok = match &select.condition {
            RowCondition::Every => true,
            RowCondition::Tested(cond) => {
                self.expr_is_pushdown_total(steps, select, cond.as_ref())
                    == CutPushdownTotality::Total
            }
        };
        let probe_ok = match &select.probe {
            ProbeMark::Unmarked | ProbeMark::Probed(_) => true,
            ProbeMark::Filtered(extra) => {
                self.expr_is_pushdown_total(steps, select, extra) == CutPushdownTotality::Total
            }
        };
        let items_ok = match &select.columns {
            SelectedColumns::All => true,
            SelectedColumns::Items(shared) => shared.as_ref().iter().all(|item| {
                self.expr_is_pushdown_total(steps, select, &item.value)
                    == CutPushdownTotality::Total
            }),
        };
        if cond_ok && probe_ok && items_ok {
            CutPushdownTotality::Total
        } else {
            CutPushdownTotality::Fallible
        }
    }
    /// Verify that `expr` cannot fail at bind or evaluation time on any row of `select`.
    fn expr_is_pushdown_total(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        expr: &PlanExpression,
    ) -> CutPushdownTotality {
        let total = match expr {
            PlanExpression::Column(col_ref) => {
                matches!(col_ref.alias, SourceAlias::Unwritten)
                    || Option::<ResolvedColumn>::from(
                        self.columns.resolve_select_column(steps, select, col_ref),
                    )
                    .is_some()
            }
            PlanExpression::Literal(
                PlanConstant::Text(_) | PlanConstant::Number(PlanNumber::Whole(_)),
            )
            | PlanExpression::Number(PlanNumber::Whole(_)) => true,
            PlanExpression::Compare(cmp) => {
                self.expr_is_pushdown_total(steps, select, &cmp.left) == CutPushdownTotality::Total
                    && self.expr_is_pushdown_total(steps, select, &cmp.right)
                        == CutPushdownTotality::Total
            }
            PlanExpression::And(pair) | PlanExpression::Or(pair) => {
                self.expr_is_pushdown_total(steps, select, &pair.left) == CutPushdownTotality::Total
                    && self.expr_is_pushdown_total(steps, select, &pair.right)
                        == CutPushdownTotality::Total
            }
            PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
                self.expr_is_pushdown_total(steps, select, &pair.left) == CutPushdownTotality::Total
                    && matches!(
                        pair.right.as_ref(),
                        PlanExpression::List(items)
                            if items.iter().all(|item| {
                                self.expr_is_pushdown_total(steps, select, item)
                                    == CutPushdownTotality::Total
                            })
                    )
            }
            PlanExpression::Not(inner) => {
                self.expr_is_pushdown_total(steps, select, inner) == CutPushdownTotality::Total
            }
            PlanExpression::Call(call) => {
                self.call_is_pushdown_total(steps, select, call) == CutPushdownTotality::Total
            }
            PlanExpression::List(_)
            | PlanExpression::Literal(
                PlanConstant::Absent
                | PlanConstant::List(_)
                | PlanConstant::Map(_)
                | PlanConstant::Number(PlanNumber::Fraction(_)),
            )
            | PlanExpression::Number(PlanNumber::Fraction(_)) => false,
        };
        if total {
            CutPushdownTotality::Total
        } else {
            CutPushdownTotality::Fallible
        }
    }
    /// Verify that a scalar function call cannot fail at bind or evaluation time.
    fn call_is_pushdown_total(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        call: &FunctionCall,
    ) -> CutPushdownTotality {
        let fn_ok = match call.function {
            Function::Lower
            | Function::Camel
            | Function::Kebab
            | Function::Pascal
            | Function::Snake => call.arguments.len() == 1_usize,
            Function::StartsWith
            | Function::EndsWith
            | Function::FloatTextGreaterOrEqual
            | Function::NaturalLess
            | Function::NumericGreaterOrEqual
            | Function::IntegerSuccessor => call.arguments.len() == 2_usize,
            Function::Concat => true,
            Function::GlobAny => {
                call.arguments.len() == 2_usize
                    && match call.arguments.get(1_usize) {
                        Some(PlanExpression::Literal(PlanConstant::Text(_))) => true,
                        Some(PlanExpression::List(items)) => items.iter().all(|item| {
                            matches!(item, PlanExpression::Literal(PlanConstant::Text(_)))
                        }),
                        _ => false,
                    }
            }
            Function::Matches => false,
        };
        let args_ok = fn_ok
            && call.arguments.iter().enumerate().all(|(idx, arg)| {
                (call.function == Function::GlobAny
                    && idx == 1_usize
                    && matches!(arg, PlanExpression::List(_)))
                    || self.expr_is_pushdown_total(steps, select, arg) == CutPushdownTotality::Total
            });
        if args_ok {
            CutPushdownTotality::Total
        } else {
            CutPushdownTotality::Fallible
        }
    }
}

impl<
    State: StateServicePort,
    ColumnsOps: ColumnsServicePort,
    OriginOps: OriginServicePort,
    I: Instruments,
    Policy: LocalityServicePort,
> PushdownServicePort for PushdownService<I, Policy, ColumnsOps, OriginOps, State>
{
    /// Push total single-source conjuncts from `Wide` multi-source selects into `Local` child selects.
    ///
    /// Every pushed select projects all columns of its source so its output width equals its input
    /// width, guaranteeing `Multiplicity::All` unconditionally even if a worker binding overrides a
    /// catalog base with a supplied relation. Cross-file column trimming is still performed downstream
    /// by `crossing_columns`.
    fn pushdown_cut_filters(
        &self,
        steps: &mut Steps,
        rule: RuleOrdinal,
        rule_emit: &mut RuleEmit,
    ) -> Presence {
        let point = concat!(module_path!(), stringify!(::pushdown_cut_filters)).into();
        self.instruments.measure(point, || {
            let local = self
                .locality
                .compute_local_steps(steps, rule, AnchorMode::Ordinary, &[]);
            let old_calls = &steps[..];
            let mut plans: Vec<Option<SelectPushdownPlan>> = Vec::with_capacity(old_calls.len());
            let mut any_pushed = Presence::Absent;
            for (place, call) in old_calls.iter().enumerate() {
                let step_num = StepNumber::from(place);
                let planned = if self.columns.locality_at(&local, step_num) == Locality::Wide
                    && let OperatorCall::Select(select) = call
                {
                    self.plan_select_pushdown(steps, &local, select)
                } else {
                    None
                };
                if planned.is_some() {
                    any_pushed = Presence::Present;
                }
                plans.push(planned);
            }
            if any_pushed == Presence::Absent || step_ordering(steps) != StepOrdering::Topological {
                return Presence::Absent;
            }
            let config = PushdownConfig {
                canon_alias: SourceAlias::Written(AliasName::from(PUSHED_SOURCE_ALIAS.to_owned())),
            };
            self.rebuild_pushed_steps(steps, rule_emit, &config, plans);
            Presence::Present
        })
    }
}

/// Verify that every step's direct inputs strictly precede it in step order.
fn step_ordering(steps: &Steps) -> StepOrdering {
    let ordered = steps
        .as_ref()
        .inputs
        .iter()
        .enumerate()
        .all(|(idx, ins)| ins.iter().all(|&src| usize::from(src) < idx));
    if ordered {
        StepOrdering::Topological
    } else {
        StepOrdering::NonTopological
    }
}

/// Mutable accumulator used while rebuilding steps in topological order.
struct RebuiltSteps {
    /// Emitted operator calls in new step order.
    calls: Vec<OperatorCall>,
    /// Direct input step lists in new step order.
    inputs: Vec<Vec<StepNumber>>,
    /// Admitted shapes in new step order.
    shapes: Vec<Shape>,
    /// Direct base provenance lists in new step order.
    bases: Vec<Vec<BaseUse>>,
    /// Emit presence flags in new step order.
    emitted: Vec<Presence>,
    /// Deduplication index for newly inserted single-source pushed filters.
    pushed_cache: FxHashMap<SelectArguments, StepNumber>,
}

/// Look up a previously emitted remapped step ordinal in `old_to_new`.
fn lookup_remapped(old_to_new: &[StepNumber], src: StepNumber) -> StepNumber {
    let resolved = old_to_new.get(usize::from(src)).copied();
    debug_assert!(
        resolved.is_some(),
        "topologically validated step input must already be remapped"
    );
    resolved.unwrap_or(src)
}

/// Rebuild reader edges and remapped emits, replacing `steps` and `rule_emit` in place.
fn finalize_rebuilt_steps(
    steps: &mut Steps,
    rule_emit: &mut RuleEmit,
    old_to_new: &[StepNumber],
    rebuilt: RebuiltSteps,
) {
    let mut new_readers = vec![Vec::new(); rebuilt.calls.len()];
    for (idx, ins) in rebuilt.inputs.iter().enumerate() {
        let step_num = StepNumber::from(idx);
        for &src in ins {
            if let Some(list) = new_readers.get_mut(usize::from(src))
                && !list.contains(&step_num)
            {
                list.push(step_num);
            }
        }
    }
    let remap_emit = |emit: &RuleEmit| match emit {
        RuleEmit::Unwritten => RuleEmit::Unwritten,
        RuleEmit::Written(written) => RuleEmit::Written(PlanEmit {
            step: lookup_remapped(old_to_new, written.step),
            subject: written.subject.clone(),
            key: written.key.clone(),
            subject_column: written.subject_column,
        }),
    };
    let new_emits = steps
        .as_ref()
        .emits
        .iter()
        .map(|(&ord, emit)| (ord, remap_emit(emit)))
        .collect();
    *rule_emit = remap_emit(rule_emit);
    let file_inventory = steps.as_ref().file_inventory;
    *steps = Steps::from(StepsInner {
        calls: rebuilt.calls,
        readers: new_readers,
        inputs: rebuilt.inputs,
        shapes: rebuilt.shapes,
        emitted: rebuilt.emitted,
        emits: new_emits,
        bases: rebuilt.bases,
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory,
    });
}

/// Verify no two sources of `select` share the same written alias.
fn written_alias_distinctness(select: &SelectArguments) -> AliasDistinctness {
    let mut seen: FxHashSet<&AliasName> = FxHashSet::default();
    for src in &select.sources {
        if let SourceAlias::Written(name) = &src.alias
            && !seen.insert(name)
        {
            return AliasDistinctness::Duplicate;
        }
    }
    AliasDistinctness::Distinct
}

/// Flatten top-level `And` conjuncts of an arbitrary [`PlanExpression`] preserving left-to-right order.
fn flatten_expr_and(expr: &PlanExpression) -> Vec<&PlanExpression> {
    let mut terms = Vec::new();
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        if let PlanExpression::And(pair) = node {
            stack.push(&pair.right);
            stack.push(&pair.left);
        } else {
            terms.push(node);
        }
    }
    terms
}

/// Fold a list of conjuncts into a left-associated `And` tree, or `None` when empty.
fn fold_and(items: Vec<PlanExpression>) -> Option<PlanExpression> {
    let mut iter = items.into_iter();
    let first = iter.next()?;
    Some(iter.fold(first, |acc, next| {
        PlanExpression::And(ExpressionPair {
            left: Box::new(acc),
            right: Box::new(next),
        })
    }))
}

/// Rewrite every column reference's alias inside `expr` to `canon_alias`.
fn rewrite_expr_alias(expr: &PlanExpression, canon_alias: &SourceAlias) -> PlanExpression {
    match expr {
        PlanExpression::Column(col) => PlanExpression::Column(ExpressionColumn {
            column: col.column.clone(),
            alias: canon_alias.clone(),
        }),
        PlanExpression::Literal(constant) => PlanExpression::Literal(constant.clone()),
        PlanExpression::Number(num) => PlanExpression::Number(*num),
        PlanExpression::Not(inner) => {
            PlanExpression::Not(Box::new(rewrite_expr_alias(inner, canon_alias)))
        }
        PlanExpression::And(pair) => PlanExpression::And(ExpressionPair {
            left: Box::new(rewrite_expr_alias(&pair.left, canon_alias)),
            right: Box::new(rewrite_expr_alias(&pair.right, canon_alias)),
        }),
        PlanExpression::Or(pair) => PlanExpression::Or(ExpressionPair {
            left: Box::new(rewrite_expr_alias(&pair.left, canon_alias)),
            right: Box::new(rewrite_expr_alias(&pair.right, canon_alias)),
        }),
        PlanExpression::In(pair) => PlanExpression::In(ExpressionPair {
            left: Box::new(rewrite_expr_alias(&pair.left, canon_alias)),
            right: Box::new(rewrite_expr_alias(&pair.right, canon_alias)),
        }),
        PlanExpression::NotIn(pair) => PlanExpression::NotIn(ExpressionPair {
            left: Box::new(rewrite_expr_alias(&pair.left, canon_alias)),
            right: Box::new(rewrite_expr_alias(&pair.right, canon_alias)),
        }),
        PlanExpression::Compare(cmp) => PlanExpression::Compare(RowComparison {
            comparator: cmp.comparator,
            left: Box::new(rewrite_expr_alias(&cmp.left, canon_alias)),
            right: Box::new(rewrite_expr_alias(&cmp.right, canon_alias)),
        }),
        PlanExpression::List(items) => PlanExpression::List(
            items
                .iter()
                .map(|item| rewrite_expr_alias(item, canon_alias))
                .collect(),
        ),
        PlanExpression::Call(call) => PlanExpression::Call(FunctionCall {
            function: call.function,
            arguments: call
                .arguments
                .iter()
                .map(|arg| rewrite_expr_alias(arg, canon_alias))
                .collect(),
        }),
    }
}
