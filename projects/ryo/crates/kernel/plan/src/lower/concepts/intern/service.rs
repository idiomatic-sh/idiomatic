//! Load-wide literal interning, relation remapping, and refusal formatting helpers.

use crate::expansion::types::{ExpandedFailure, ExpandedPack};
use crate::lower::concepts::canonical::service::canonicalize_select_in_place;
use crate::lower::concepts::canonical::types::UnwrittenMode;
use crate::lower::concepts::intern::types::{RelationKey, SharedPlanData};
use crate::lower::constants::{
    CAPTURE_SEPARATOR, PLACEHOLDER_TRUE, PRODUCER_ALIAS_PREFIX, QUERY_PACK_ALIAS,
};
use crate::lower::errors::PlanError;
use crate::lower::types::{
    PackAlias, PackPrograms, Plan, PlanLoweringError, PlanRelation, RuleRole, UnplannedLine,
    UnplannedPack, UnplannedRule, WrittenText,
};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{
    CaptureSeparator, LiteralText, OperatorCall, PlanConstant, PlanNumber, RelationInput,
    RowCondition, RuleOrdinal, SelectedColumns, WholeNumber,
};
use ryo_ryoql::ParameterType;
use ryo_table::{Count, Shape};

/// Intern literals and normalize select aliases for a batch of steps.
#[derive(Debug)]
pub(crate) struct StepInterner<I> {
    /// Shared with the enclosing lowering service.
    instruments: I,
}

impl<I: Instruments> StepInterner<I> {
    /// Bind the adapter once at construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Intern `Capture` separators and shared literal payloads across `steps`.
    pub(crate) fn intern_steps(
        &self,
        shared: &mut SharedPlanData,
        steps: &mut [OperatorCall],
        shapes: &[Shape],
    ) {
        let point = concat!(module_path!(), stringify!(::intern_steps)).into();
        self.instruments.measure(point, || {
            for call in steps {
                match call {
                    OperatorCall::Capture(capture) => {
                        if matches!(capture.separator, CaptureSeparator::Unwritten) {
                            capture.separator = CaptureSeparator::Written(LiteralText::from(
                                CAPTURE_SEPARATOR.to_owned(),
                            ));
                        }
                    }
                    OperatorCall::Rows(rows) => intern_set(&mut shared.rows, rows),
                    OperatorCall::Select(select) => {
                        let mode = if let [src] = select.sources.as_slice()
                            && let Some(shape) = shapes.get(usize::from(src.step))
                        {
                            UnwrittenMode::CheckedShape(shape)
                        } else {
                            UnwrittenMode::PreserveAll
                        };
                        canonicalize_select_in_place(select, mode);
                        if let RowCondition::Tested(cond) = &mut select.condition {
                            intern_set(&mut shared.conditions, cond);
                        }
                        if let SelectedColumns::Items(items) = &mut select.columns {
                            intern_set(&mut shared.projections, items);
                        }
                    }
                    OperatorCall::Base(_)
                    | OperatorCall::Union(_)
                    | OperatorCall::Antijoin(_)
                    | OperatorCall::AsOf(_)
                    | OperatorCall::OrderedMatch(_)
                    | OperatorCall::Axis(_)
                    | OperatorCall::Closure(_)
                    | OperatorCall::Follow(_)
                    | OperatorCall::Cycles(_)
                    | OperatorCall::OrderedDfs(_)
                    | OperatorCall::Worklist(_)
                    | OperatorCall::GroupCount(_)
                    | OperatorCall::GroupDigest(_)
                    | OperatorCall::GroupMin(_)
                    | OperatorCall::GroupMax(_)
                    | OperatorCall::GroupOrdinal(_)
                    | OperatorCall::Order(_)
                    | OperatorCall::Project(_)
                    | OperatorCall::Extend(_)
                    | OperatorCall::Difference(_)
                    | OperatorCall::Intersection(_)
                    | OperatorCall::Rank(_)
                    | OperatorCall::Words(_)
                    | OperatorCall::SpanBounds(_)
                    | OperatorCall::SpanBetween(_)
                    | OperatorCall::Replace(_)
                    | OperatorCall::SourceMatches(_)
                    | OperatorCall::FitsRendered(_)
                    | OperatorCall::RenderSyntax(_)
                    | OperatorCall::Prefixes(_)
                    | OperatorCall::SubtreeClass(_) => {}
                }
            }
        });
    }
}

/// Replace `value` with an equal previously interned copy, or insert it.
fn intern_set<T>(set: &mut FxHashSet<T>, value: &mut T)
where
    T: Clone + Eq + std::hash::Hash,
{
    if let Some(existing) = set.get(value) {
        value.clone_from(existing);
    } else {
        let _inserted = set.insert(value.clone());
    }
}

/// Produce a placeholder constant of `kind` for `judge` lowering.
pub(crate) fn placeholder_value(kind: ParameterType) -> PlanConstant {
    match kind {
        ParameterType::Flag => PlanConstant::Text(LiteralText::from(PLACEHOLDER_TRUE.to_owned())),
        ParameterType::Number => PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(0_i64))),
        ParameterType::Text => PlanConstant::Text(LiteralText::from(String::new())),
        ParameterType::Numbers
        | ParameterType::Texts
        | ParameterType::TextSets
        | ParameterType::Tables => PlanConstant::List(Vec::new()),
    }
}

/// Convert an [`ExpandedFailure`] into its public [`PlanError`].
pub(crate) fn failure_to_plan_error(failure: &ExpandedFailure) -> PlanError {
    match failure {
        ExpandedFailure::Lowering(err) => PlanError::Unplanned(err.clone()),
        ExpandedFailure::Admission {
            step,
            origin,
            span,
            fault,
        } => PlanError::Admission {
            step: *step,
            origin: origin.clone(),
            span: *span,
            fault: fault.clone(),
        },
    }
}

/// Record observing-pack refusal lines (`query` + `producer {i}` in first-seen order).
pub(crate) fn record_observing_pack_refusal(
    pack: &PackPrograms,
    expanded: &ExpandedPack,
    plan: &mut Plan,
) -> Count {
    let error = if let [only] = expanded.unplanned.as_slice()
        && let ExpandedFailure::Lowering(PlanLoweringError::NotGiven(name)) = &only.failure
    {
        PlanError::Unplanned(PlanLoweringError::NotGiven(name.clone()))
    } else {
        let mut producer_aliases: FxHashMap<RuleOrdinal, PackAlias> = FxHashMap::default();
        let mut next_producer = 0_usize;
        for rule in &pack.rules {
            if rule.role == RuleRole::Observed {
                let _entry = producer_aliases.entry(rule.ordinal).or_insert_with(|| {
                    let label = PackAlias::from(format!("{PRODUCER_ALIAS_PREFIX}{next_producer}"));
                    next_producer += 1;
                    label
                });
            }
        }
        let mut lines = Vec::with_capacity(expanded.unplanned.len());
        for failed in &expanded.unplanned {
            let alias = if failed.role == RuleRole::Emits {
                PackAlias::from(QUERY_PACK_ALIAS.to_owned())
            } else {
                producer_aliases
                    .entry(failed.ordinal)
                    .or_insert_with(|| {
                        let label =
                            PackAlias::from(format!("{PRODUCER_ALIAS_PREFIX}{next_producer}"));
                        next_producer += 1;
                        label
                    })
                    .clone()
            };
            let reason = match &failed.failure {
                ExpandedFailure::Lowering(err) => err.clone(),
                ExpandedFailure::Admission { fault, .. } => {
                    PlanLoweringError::Unread(WrittenText::from(fault.to_string()))
                }
            };
            lines.push(UnplannedLine { alias, reason });
        }
        PlanError::UnplannedPack(UnplannedPack { lines })
    };
    let mut refused_count = 0_usize;
    for rule in &pack.rules {
        if rule.role == RuleRole::Emits && !rule.context.observations.is_empty() {
            refused_count += 1;
            plan.unplanned.push(UnplannedRule {
                rule: rule.ordinal,
                reason: error.clone(),
            });
        }
    }
    Count::from(refused_count)
}

/// Remap pack-local `RelationInput` indices into load-wide `plan_relations`.
pub(crate) fn remap_pack_relations(
    expanded: &mut ExpandedPack,
    plan_relations: &mut Vec<PlanRelation>,
    relation_map: &mut FxHashMap<RelationKey, RelationInput>,
) {
    let mut local_to_global = Vec::with_capacity(expanded.relations.len());
    for relation in &expanded.relations {
        let key = RelationKey {
            name: relation.name.clone(),
            source: relation.source,
        };
        let global = *relation_map.entry(key).or_insert_with(|| {
            let id = RelationInput::from(u32::try_from(plan_relations.len()).unwrap_or(u32::MAX));
            plan_relations.push(relation.clone());
            id
        });
        local_to_global.push(global);
    }
    for call in &mut expanded.steps.as_mut().calls {
        if let OperatorCall::Base(input) = call {
            let idx = usize::try_from(u32::from(*input)).unwrap_or(usize::MAX);
            if let Some(&mapped) = local_to_global.get(idx) {
                *input = mapped;
            }
        }
    }
}
