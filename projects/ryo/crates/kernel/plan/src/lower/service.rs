//! Plan lowering, logical program merging, and query judgment service.

use crate::expansion::interface::ExpandRequest;
use crate::expansion::interface::ExpansionServicePort;
use crate::expansion::types::ExpandedPack;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::RuleRole;
use crate::expansion::types::Steps;
use crate::expansion::types::StepsInner;
use crate::kind_check::interface::KindCheckServicePort;
use crate::kind_check::types::KindVerdict;
use crate::lower::concepts::judge::interface::JudgeServicePort;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::concepts::merge::interface::MergeServicePort;
use crate::lower::concepts::split::interface::SplitServicePort;
use crate::lower::concepts::step_intern::interface::StepInternServicePort;
use crate::lower::concepts::step_intern::types::{PlanRelations, RelationIndexMap};
use crate::lower::constants::PlanCount;
use crate::lower::constants::PlanOutcome;
use crate::lower::constants::PlanPoint;
use crate::lower::errors::PlanError;
use crate::lower::interface::LowerServicePort;
use crate::lower::interface::LowerStages;
use crate::lower::types::BindingNodes;
use crate::lower::types::BindingNumber;
use crate::lower::types::JudgedQuery;
use crate::lower::types::LogicalInputs;
use crate::lower::types::LowerParts;
use crate::lower::types::LowerRequest;
use crate::lower::types::MergeKeys;
use crate::lower::types::PackPrograms;
use crate::lower::types::Plan;
use crate::lower::types::PlannedRule;
use crate::lower::types::PreparedLogical;
use crate::lower::types::SchemaResolution;
use crate::lower::types::SharedPlanData;
use crate::lower::types::SplitRuleSteps;
use crate::lower::types::StepNodes;
use crate::lower::types::UnplannedRule;
use crate::lower::types::WorkerRule;
use crate::partition::concepts::pushdown::interface::PushdownServicePort;
use crate::partition::interface::PartitionServicePort;
use crate::partition::types::PartitionedRuleData;
use crate::passes::interface::PassesServicePort;
use crate::typing::interface::TypingServicePort;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::types::LogicalCapacity;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
use std::collections::HashMap;
use std::ops::Index;

/// Borrowed context passed to [`LowerService::finish_pack_rules`].
#[derive(Clone, Copy)]
struct PackFinishInput<'a> {
    /// Number of emitters in the original pack.
    emitting_count: Count,
    /// Original pack programs.
    pack: &'a PackPrograms,
    /// Expanded pack steps and rule records.
    expanded: &'a ExpandedPack,
    /// Syntax kind vocabularies for kind checking.
    kinds: &'a KindVocabularies,
    /// Optional native unique-key column name per admitted plan relation.
    unique_keys: &'a MergeKeys,
    /// Whether rules that declare observations should be skipped after a pack-level refusal.
    skip_observing: Presence,
}

/// Own the selected pack, merge and query policies for this planner.
pub(super) struct LowerService<S, X, K, T, P, R, I, F, H, J, A, L> {
    /// Collaborators shared throughout a load.
    instruments: I,
    /// Lowering policies selected by the caller.
    parts: LowerParts<S, X, K, T, P, R>,
    /// Graph rewrites and final assembly.
    stages: LowerStages<F, H, J, A, L>,
}
impl<S, X, K, T, P, R, I, F, H, J, A, L> LowerService<S, X, K, T, P, R, I, F, H, J, A, L>
where
    S: MergeServicePort + Send + Sync,
    X: ExpansionServicePort,
    K: KindCheckServicePort,
    T: TypingServicePort,
    P: PassesServicePort,
    R: PartitionServicePort,
    I: Instruments,
    F: PushdownServicePort,
    H: SplitServicePort + Send + Sync,
    J: JudgeServicePort + Send + Sync,
    A: StepInternServicePort + Send + Sync,
    L: LogicalProgramServicePort + Send + Sync,
{
    /// Retain the graph assembled at the caller boundary.
    pub(super) fn new(
        instruments: I,
        parts: LowerParts<S, X, K, T, P, R>,
        stages: LowerStages<F, H, J, A, L>,
    ) -> Self {
        Self {
            instruments,
            parts,
            stages,
        }
    }
    /// Split, kind-check, push cut filters, and partition every emitting rule of a pack.
    fn finish_pack_rules(
        &self,
        input: PackFinishInput<'_>,
        shared_data: &mut SharedPlanData,
        plan: &mut Plan,
    ) {
        let parts = &self.parts;
        let PackFinishInput {
            emitting_count,
            pack,
            expanded,
            kinds,
            unique_keys,
            skip_observing,
        } = input;
        for failed in &expanded.unplanned {
            if failed.role != RuleRole::Emits
                || (skip_observing == Presence::Present
                    && observation_use(pack, failed.ordinal) == Presence::Present)
            {
                continue;
            }
            let error = self.stages.interner.failure_to_plan_error(&failed.failure);
            self.instruments
                .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
            plan.unplanned.push(UnplannedRule {
                rule: failed.ordinal,
                reason: error,
            });
        }
        let single_rule_pack = usize::from(emitting_count) == 1;

        for rule in &expanded.rules {
            if rule.role != RuleRole::Emits
                || (skip_observing == Presence::Present
                    && observation_use(pack, rule.ordinal) == Presence::Present)
            {
                continue;
            }
            let SplitRuleSteps {
                steps: mut rule_steps,
                emit: mut rule_emit,
            } = if single_rule_pack {
                SplitRuleSteps {
                    steps: expanded.steps.clone(),
                    emit: rule.emit.clone(),
                }
            } else {
                self.stages
                    .reachability
                    .split_rule_steps(&expanded.steps, rule.ordinal, &rule.emit)
            };
            if let Some(reason) = vocabulary_error(parts.kind_check.check(
                &rule_steps[..],
                &plan.relations,
                kinds,
            )) {
                self.instruments
                    .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                plan.unplanned.push(UnplannedRule {
                    rule: rule.ordinal,
                    reason,
                });
                continue;
            }
            if single_rule_pack {
                self.stages.reachability.compact_disconnected(
                    &mut rule_steps,
                    rule.ordinal,
                    &mut rule_emit,
                );
            }
            if self.stages.cut_filters.pushdown_cut_filters(
                &mut rule_steps,
                rule.ordinal,
                &mut rule_emit,
            ) == Presence::Present
            {
                let compacted = parts.merge.normalize_rewritten_rule(
                    &mut rule_steps,
                    plan,
                    unique_keys,
                    shared_data,
                    rule.ordinal,
                    &rule_emit,
                );
                rule_steps = compacted.steps;
                rule_emit = compacted.emit;
            }
            let PartitionedRuleData { cut, slice, scopes } =
                PartitionedRuleData::from(parts.partition.cut(&rule_steps, rule.ordinal));
            let index = Count::from(plan.rules.len());
            let _prev = plan.indices.insert(rule.ordinal, index);
            plan.rules.push(PlannedRule {
                rule: rule.ordinal,
                steps: StepsInner::from(rule_steps).calls,
                emit: rule_emit,
                cut,
                slice,
                scopes,
            });
            self.instruments
                .outcome(PlanPoint::Lower.into(), PlanOutcome::Accepted.into());
        }
    }

    /// Execute `judge` priority: typed checks -> lowering/admission/emit -> kind check.
    fn judge_query(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let typed = self
            .parts
            .typing
            .check(query)
            .map_err(|fault| PlanError::Refused(CheckError::from(*fault)))?;

        if !query.observations.is_empty() {
            return Ok(JudgedQuery {
                steps: typed.steps,
                headings: typed.headings,
            });
        }

        let JudgePack { pack, declared } = self.stages.query_packs.build_judge_pack(query);
        let mut expanded = self.parts.expand.expand(ExpandRequest {
            pack: &pack,
            hosted: &query.hosted,
            declared: &declared,
            bound_observations: &query.observations,
        });
        if let Some(failed) = expanded.unplanned.first() {
            return Err(self.stages.interner.failure_to_plan_error(&failed.failure));
        }
        self.parts.passes.mark(&mut expanded.steps);
        let Some(RuleEmit::Written(written_emit)) = expanded.rules.first().map(|rule| &rule.emit)
        else {
            return Err(PlanError::MissingEmit);
        };
        if !kinds.0.is_empty()
            && let Some(reason) = vocabulary_error(self.parts.kind_check.check(
                &expanded.steps[..],
                &expanded.relations,
                kinds,
            ))
        {
            return Err(reason);
        }
        let steps = self
            .stages
            .reachability
            .count_reachable_steps(&expanded.steps, written_emit.step);
        Ok(JudgedQuery {
            steps,
            headings: typed.headings,
        })
    }
}

impl<S, X, K, T, P, R, I, F, H, J, A, L> LowerServicePort
    for LowerService<S, X, K, T, P, R, I, F, H, J, A, L>
where
    S: MergeServicePort + Send + Sync,
    X: ExpansionServicePort,
    K: KindCheckServicePort,
    T: TypingServicePort,
    P: PassesServicePort,
    R: PartitionServicePort,
    I: Instruments,
    F: PushdownServicePort,
    H: SplitServicePort + Send + Sync,
    J: JudgeServicePort + Send + Sync,
    A: StepInternServicePort + Send + Sync,
    L: LogicalProgramServicePort + Send + Sync,
{
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        let lower_start = self.instruments.enter(PlanPoint::Lower.into());
        let mut plan = Plan {
            relations: Vec::new(),
            rules: Vec::new(),
            unplanned: Vec::new(),
            indices: HashMap::new(),
        };
        let mut relation_map = RelationIndexMap::default();
        let mut shared_data = SharedPlanData::default();
        let mut total_emitting = 0_usize;
        let merge = &self.parts.merge;

        for pack in request.packs {
            let pack_start = self.instruments.enter(PlanPoint::LowerPack.into());
            let emitting_in_pack = pack
                .rules
                .iter()
                .filter(|rule| rule.role == RuleRole::Emits)
                .count();
            total_emitting += emitting_in_pack;

            let mut expanded = self.parts.expand.expand(ExpandRequest {
                pack,
                hosted: request.hosted,
                declared: request.declared,
                bound_observations: &[],
            });
            let mut plan_relations = PlanRelations(std::mem::take(&mut plan.relations));
            self.stages.interner.remap_pack_relations(
                &mut expanded,
                &mut plan_relations,
                &mut relation_map,
            );
            plan.relations = plan_relations.0;
            self.parts.passes.mark(&mut expanded.steps);
            let unique_keys = merge.normalize_pack(&mut expanded.steps, &plan, &mut shared_data);
            compact_pack_storage(&mut expanded.steps, Count::from(emitting_in_pack));
            if request.packs.len() == 1_usize {
                shared_data = SharedPlanData::default();
            }

            let pack_steps = expanded.steps.0.calls.len();
            let has_observers = pack
                .rules
                .iter()
                .any(|rule| rule.role == RuleRole::Observed);
            let skip_observing = if has_observers && !expanded.unplanned.is_empty() {
                let refused = self
                    .stages
                    .interner
                    .record_observing_pack_refusal(pack, &expanded, &mut plan);
                for _ in 0..usize::from(refused) {
                    self.instruments
                        .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                }
                Presence::Present
            } else {
                Presence::Absent
            };
            plan.rules.reserve(emitting_in_pack);
            plan.indices.reserve(emitting_in_pack);
            self.finish_pack_rules(
                PackFinishInput {
                    emitting_count: Count::from(emitting_in_pack),
                    pack,
                    expanded: &expanded,
                    kinds: request.kinds,
                    unique_keys: &unique_keys,
                    skip_observing,
                },
                &mut shared_data,
                &mut plan,
            );

            self.instruments.leave(
                pack_start,
                &[
                    MeasurementCount {
                        name: PlanCount::RowsIn.into(),
                        value: u64::try_from(pack.rules.len()).unwrap_or(u64::MAX).into(),
                    },
                    MeasurementCount {
                        name: PlanCount::RowsOut.into(),
                        value: u64::try_from(pack_steps).unwrap_or(u64::MAX).into(),
                    },
                ],
            );
        }

        self.instruments.leave(
            lower_start,
            &[
                MeasurementCount {
                    name: PlanCount::RowsIn.into(),
                    value: u64::try_from(total_emitting).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: PlanCount::RowsOut.into(),
                    value: u64::try_from(plan.rules.len()).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        plan
    }

    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        let start = self.instruments.enter(PlanPoint::Logical.into());
        let prepared = self.parts.merge.build_logical_plan(plan, rules);
        let node_count = prepared.nodes.len();
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: PlanCount::RowsIn.into(),
                    value: u64::try_from(rules.len()).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: PlanCount::RowsOut.into(),
                    value: u64::try_from(node_count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        prepared
    }
    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a> {
        let PreparedLogical {
            declarations,
            nodes,
            subjects,
            emits,
            ..
        } = inputs.prepared;
        let borrowed_lists = &inputs.lists;
        let mut program = LogicalProgram::default();
        self.stages.programs.reserve_logical(
            &mut program,
            LogicalCapacity {
                sources: Count::from(declarations.len()),
                nodes: Count::from(nodes.len()),
                emits: Count::from(emits.len()),
            },
        );
        for decl in declarations {
            self.stages.programs.input(
                &mut program,
                PlanInput::from(&decl.input),
                decl.shape.clone(),
            );
        }
        for (merged, node_inputs) in nodes.iter().zip(borrowed_lists) {
            let _id = self.stages.programs.node(
                &mut program,
                LogicalNode {
                    call: merged.call.as_ref(),
                    inputs: PlanInputList(node_inputs.as_slice()),
                    scope: merged.scope,
                },
            );
        }
        for subject_rec in subjects {
            self.stages
                .programs
                .subject(&mut program, subject_rec.node, subject_rec.subject);
        }
        for emit_rec in emits {
            self.stages.programs.emit(
                &mut program,
                emit_rec.rule,
                emit_rec.node,
                emit_rec.subject_column,
            );
        }
        program
    }

    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let start = self.instruments.enter(PlanPoint::Judge.into());
        let result = self.judge_query(query, kinds);
        let outcome = if result.is_ok() {
            PlanOutcome::Accepted
        } else {
            PlanOutcome::Refused
        };
        self.instruments
            .outcome(PlanPoint::Judge.into(), outcome.into());
        let rows_out = match &result {
            Ok(judged) => u64::from(judged.steps),
            Err(_) => 0,
        };
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: PlanCount::RowsIn.into(),
                    value: u64::try_from(query.linked.steps.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: PlanCount::RowsOut.into(),
                    value: rows_out.into(),
                },
            ],
        );
        result
    }
}

impl Index<(BindingNumber, StepNumber)> for StepNodes {
    type Output = PlanNodeId;

    fn index(&self, (binding, step): (BindingNumber, StepNumber)) -> &Self::Output {
        let steps = Index::index(self.as_ref(), &binding);
        Index::index(steps, usize::from(step))
    }
}

impl<'a> From<(&'a StepNodes, BindingNumber)> for BindingNodes<'a> {
    fn from((nodes, binding): (&'a StepNodes, BindingNumber)) -> Self {
        match nodes.as_ref().get(&binding) {
            Some(list) => Self::Present(list.as_slice()),
            None => Self::Absent,
        }
    }
}

impl<'a> From<&'a PreparedLogical<'_>> for LogicalInputs<'a> {
    fn from(prepared: &'a PreparedLogical<'_>) -> Self {
        Self {
            prepared,
            lists: prepared
                .nodes
                .iter()
                .map(|node| node.inputs.iter().map(PlanInput::from).collect())
                .collect(),
        }
    }
}

impl AsRef<StepNodes> for PreparedLogical<'_> {
    fn as_ref(&self) -> &StepNodes {
        &self.bindings
    }
}

impl From<PreparedLogical<'_>> for StepNodes {
    fn from(plan: PreparedLogical<'_>) -> Self {
        plan.bindings
    }
}

impl<T> From<Option<T>> for SchemaResolution<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(item) => Self::Resolved(item),
            None => Self::Unresolved,
        }
    }
}
impl<T> From<SchemaResolution<T>> for Option<T> {
    fn from(value: SchemaResolution<T>) -> Self {
        match value {
            SchemaResolution::Resolved(item) => Some(item),
            SchemaResolution::Unresolved => None,
        }
    }
}

/// Trim the expanded graph once all pack-wide passes have run.
fn compact_pack_storage(steps: &mut Steps, emitting_in_pack: Count) {
    let inner = &mut steps.0;
    inner.calls.shrink_to_fit();
    inner.inputs.shrink_to_fit();
    inner.shapes.shrink_to_fit();
    inner.bases.shrink_to_fit();
    if usize::from(emitting_in_pack) > 1_usize {
        inner.readers = Vec::new();
        inner.emitted = Vec::new();
    }
}

/// Only rules that emit an observation can depend on a refused producer.
fn observation_use(pack: &PackPrograms, ordinal: RuleOrdinal) -> Presence {
    if pack.rules.iter().any(|rule| {
        rule.ordinal == ordinal
            && rule.role == RuleRole::Emits
            && !rule.context.observations.is_empty()
    }) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Preserve which vocabulary rejected the spelling at both planning entry points.
fn vocabulary_error(verdict: KindVerdict) -> Option<PlanError> {
    match verdict {
        KindVerdict::Known => None,
        KindVerdict::Unknown(kind) => Some(PlanError::UnknownKind(kind)),
        KindVerdict::UnknownField(field) => Some(PlanError::UnknownField(field)),
    }
}
