//! Load-wide literal interning, relation remapping, and refusal formatting helpers.
use super::interface::InternServicePort;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RuleRole;
use crate::expansion::types::{ExpandedFailure, ExpandedPack};
use crate::lower::concepts::canonical::interface::SelectNormalizationServicePort;
use crate::lower::concepts::intern::types::RelationKey;
use crate::lower::constants::CAPTURE_SEPARATOR;
use crate::lower::constants::PLACEHOLDER_TRUE;
use crate::lower::constants::PRODUCER_ALIAS_PREFIX;
use crate::lower::constants::QUERY_PACK_ALIAS;
use crate::lower::errors::PackAlias;
use crate::lower::errors::PlanError;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::UnplannedLine;
use crate::lower::errors::UnplannedPack;
use crate::lower::errors::WrittenText;
use crate::lower::types::PackPrograms;
use crate::lower::types::Plan;
use crate::lower::types::SharedPlanData;
use crate::lower::types::UnplannedRule;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_ryoql::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use std::hash::Hash;

/// Intern literals and normalize select aliases for a batch of steps.
#[derive(Debug)]
pub(super) struct InternService<I, N> {
    /// Shared with the lowering service.
    instruments: I,
    /// Normalization operations required by this pass.
    normalization: N,
}

impl<I: Instruments, N: SelectNormalizationServicePort> InternService<I, N> {
    /// Bind the recorder and normalization contract for this pass.
    pub(super) const fn new(instruments: I, normalization: N) -> Self {
        Self {
            instruments,
            normalization,
        }
    }
}

/// Replace `value` with an equal previously interned copy, or insert it.
fn intern_set<T>(set: &mut FxHashSet<T>, value: &mut T)
where
    T: Clone + Eq + Hash,
{
    if let Some(existing) = set.get(value) {
        value.clone_from(existing);
    } else {
        let _inserted = set.insert(value.clone());
    }
}

impl<I: Instruments, N: SelectNormalizationServicePort> InternServicePort for InternService<I, N> {
    /// Intern `Capture` separators and shared literal payloads across `steps`.
    fn intern_steps(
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
                        self.normalization.normalize_select(select, shapes);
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
    /// Convert an [`ExpandedFailure`] into its public [`PlanError`].
    fn failure_to_plan_error(&self, failure: &ExpandedFailure) -> PlanError {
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
    fn record_observing_pack_refusal(
        &self,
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
                        let label =
                            PackAlias::from(format!("{PRODUCER_ALIAS_PREFIX}{next_producer}"));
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
    fn remap_pack_relations(
        &self,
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
                let id =
                    RelationInput::from(u32::try_from(plan_relations.len()).unwrap_or(u32::MAX));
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
}
