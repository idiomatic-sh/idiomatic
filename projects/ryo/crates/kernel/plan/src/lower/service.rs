//! Plan lowering, logical program merging, and query judgment service.

use crate::expansion::interface::{Expand, ExpandRequest};
use crate::expansion::service::calls;
use crate::expansion::types::{ExpandedPack, StepsInner};
use crate::kind_check::interface::KindCheck;
use crate::kind_check::types::KindVerdict;
use crate::lower::concepts::bases::service::{assemble_logical_program, borrow_input};
use crate::lower::concepts::intern::service::{
    failure_to_plan_error, record_observing_pack_refusal, remap_pack_relations,
};
use crate::lower::concepts::intern::types::RelationKey;
use crate::lower::concepts::judge::service::QueryPacks;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::concepts::split::service::{
    StepReachability, compact_disconnected, split_rule_steps,
};
use crate::lower::constants::{PlanCount, PlanOutcome, PlanPoint};
use crate::lower::errors::PlanError;
use crate::lower::interface::MergeServicePort as _;
use crate::lower::interface::{LowerServicePort, MergeSessionsServicePort};
use crate::lower::types::LowerParts;
use crate::lower::types::PreparedLogical;
use crate::lower::types::SharedPlanData;
use crate::lower::types::SplitRuleSteps;
use crate::lower::types::{
    BindingNumber, JudgedQuery, LowerRequest, PackPrograms, Plan, PlannedRule, RuleEmit, RuleRole,
    StepNodes, StepNodesData, UnplannedRule, WorkerRule,
};
use crate::partition::concepts::pushdown::service::CutFilters;
use crate::partition::interface::Partition;
use crate::partition::types::PartitionedRuleData;
use crate::passes::interface::Passes;
use crate::typing::interface::TypingServicePort;
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_operators::{LogicalProgram, PlanInput, PlanNodeId, RelationInput, StepNumber};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::{CheckError, CheckedQuery};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap};

/// Collaborator environment required to construct a lowerer.
pub(super) trait LowerEnv: Send + Sync {
    /// Selected logical merge sessions.
    type Sessions: MergeSessionsServicePort;
    /// Selected query checker.
    type Typing: TypingServicePort;
    /// Pack expansion seam.
    type Expand: Expand;
    /// Syntax kind check seam.
    type KindCheck: KindCheck;
    /// Marking passes run over expanded steps.
    type Passes: Passes;
    /// Cut analysis run over each planned rule.
    type Partition: Partition;
    /// Measuring adapter injected from the composition root.
    type Instruments: Instruments;
}

impl<S, X, K, T, P, R, I> LowerEnv for LowerParts<S, X, K, T, P, R, I>
where
    S: MergeSessionsServicePort,
    X: Expand,
    K: KindCheck,
    T: TypingServicePort,
    P: Passes,
    R: Partition,
    I: Instruments,
{
    type Sessions = S;
    type Expand = X;
    type KindCheck = K;
    type Typing = T;
    type Passes = P;
    type Partition = R;
    type Instruments = I;
}

/// The same collaborator bundle projected through the service's environment.
type BoundParts<E> = LowerParts<
    <E as LowerEnv>::Sessions,
    <E as LowerEnv>::Expand,
    <E as LowerEnv>::KindCheck,
    <E as LowerEnv>::Typing,
    <E as LowerEnv>::Passes,
    <E as LowerEnv>::Partition,
    <E as LowerEnv>::Instruments,
>;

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
    unique_keys: &'a crate::lower::types::MergeKeys,
    /// Whether rules that declare observations should be skipped after a pack-level refusal.
    skip_observing: ryo_tree::tree_read::types::Presence,
}

/// Concrete [`LowerServicePort`] service holding its injected collaborators.
pub(super) struct LowerService<E: LowerEnv> {
    /// Collaborators and merge sessions bound at the composition root.
    parts: BoundParts<E>,
    /// Push file-local filters before partitioning.
    cut_filters: CutFilters<E::Instruments>,
    /// Count the distinct dependencies of each emitted result.
    reachability: StepReachability<E::Instruments>,
    /// Assemble the declarations, parameters and program of a standalone query.
    query_packs: QueryPacks<E::Instruments>,
}

impl<E> std::fmt::Debug for LowerService<E>
where
    E: LowerEnv,
    BoundParts<E>: std::fmt::Debug,
    E::Instruments: std::fmt::Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(LowerService))
            .field(stringify!(parts), &self.parts)
            .field(stringify!(cut_filters), &self.cut_filters)
            .field(stringify!(reachability), &self.reachability)
            .field(stringify!(query_packs), &self.query_packs)
            .finish()
    }
}

impl<E: LowerEnv> LowerService<E> {
    /// Construct the plan service from its injected collaborators.
    #[must_use = "Constructing LowerService has no effect unless the service is used."]
    pub(super) fn new(
        sessions: E::Sessions,
        expand: E::Expand,
        kind_check: E::KindCheck,
        typing: E::Typing,
        passes: E::Passes,
        partition: E::Partition,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            cut_filters: CutFilters::new(instruments.clone()),
            reachability: StepReachability::new(instruments.clone()),
            query_packs: QueryPacks::new(instruments.clone()),
            parts: LowerParts {
                sessions,
                expand,
                kind_check,
                typing,
                passes,
                partition,
                instruments,
            },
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
        let is_observing = |ordinal| {
            pack.rules.iter().any(|rule| {
                rule.ordinal == ordinal
                    && rule.role == RuleRole::Emits
                    && !rule.context.observations.is_empty()
            })
        };
        for failed in &expanded.unplanned {
            if failed.role != RuleRole::Emits
                || (skip_observing == ryo_tree::tree_read::types::Presence::Present
                    && is_observing(failed.ordinal))
            {
                continue;
            }
            let error = failure_to_plan_error(&failed.failure);
            parts
                .instruments
                .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
            plan.unplanned.push(UnplannedRule {
                rule: failed.ordinal,
                reason: error,
            });
        }
        let single_rule_pack = usize::from(emitting_count) == 1;

        for rule in &expanded.rules {
            if rule.role != RuleRole::Emits
                || (skip_observing == ryo_tree::tree_read::types::Presence::Present
                    && is_observing(rule.ordinal))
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
                split_rule_steps(&expanded.steps, rule.ordinal, &rule.emit)
            };
            if let KindVerdict::Unknown(unknown) =
                parts
                    .kind_check
                    .check(calls(&rule_steps), &plan.relations, kinds)
            {
                parts
                    .instruments
                    .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                plan.unplanned.push(UnplannedRule {
                    rule: rule.ordinal,
                    reason: PlanError::UnknownKind(unknown),
                });
                continue;
            }
            if single_rule_pack {
                compact_disconnected(&mut rule_steps, rule.ordinal, &mut rule_emit);
            }
            if self
                .cut_filters
                .pushdown_cut_filters(&mut rule_steps, rule.ordinal, &mut rule_emit)
                == ryo_tree::tree_read::types::Presence::Present
            {
                let compacted = parts.sessions.merge().normalize_rewritten_rule(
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
            parts
                .instruments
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

        let JudgePack { pack, declared } = self.query_packs.build_judge_pack(query);
        let mut expanded = self.parts.expand.expand(ExpandRequest {
            pack: &pack,
            hosted: &query.hosted,
            declared: &declared,
            bound_observations: &query.observations,
        });
        if let Some(failed) = expanded.unplanned.first() {
            return Err(failure_to_plan_error(&failed.failure));
        }
        self.parts.passes.mark(&mut expanded.steps);
        let Some(RuleEmit::Written(written_emit)) = expanded.rules.first().map(|rule| &rule.emit)
        else {
            return Err(PlanError::MissingEmit);
        };
        if !kinds.0.is_empty()
            && let KindVerdict::Unknown(unknown) =
                self.parts
                    .kind_check
                    .check(calls(&expanded.steps), &expanded.relations, kinds)
        {
            return Err(PlanError::UnknownKind(unknown));
        }
        let steps = self
            .reachability
            .count_reachable_steps(&expanded.steps, written_emit.step);
        Ok(JudgedQuery {
            steps,
            headings: typed.headings,
        })
    }
}

impl<E: LowerEnv> LowerServicePort for LowerService<E> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        let lower_start = self.parts.instruments.enter(PlanPoint::Lower.into());
        let mut plan = Plan {
            relations: Vec::new(),
            rules: Vec::new(),
            unplanned: Vec::new(),
            indices: HashMap::new(),
        };
        let mut relation_map: FxHashMap<RelationKey, RelationInput> = FxHashMap::default();
        let mut shared_data = SharedPlanData::default();
        let mut total_emitting = 0_usize;
        let merge = self.parts.sessions.merge();

        for pack in request.packs {
            let pack_start = self.parts.instruments.enter(PlanPoint::LowerPack.into());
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
            remap_pack_relations(&mut expanded, &mut plan.relations, &mut relation_map);
            self.parts.passes.mark(&mut expanded.steps);
            let unique_keys = merge.normalize_pack(&mut expanded.steps, &plan, &mut shared_data);
            {
                let inner = expanded.steps.as_mut();
                inner.calls.shrink_to_fit();
                inner.inputs.shrink_to_fit();
                inner.shapes.shrink_to_fit();
                inner.bases.shrink_to_fit();
                if emitting_in_pack > 1_usize {
                    inner.readers = Vec::new();
                    inner.emitted = Vec::new();
                }
            }
            if request.packs.len() == 1_usize {
                shared_data = SharedPlanData::default();
            }

            let pack_steps = expanded.steps.as_ref().calls.len();
            let has_observers = pack
                .rules
                .iter()
                .any(|rule| rule.role == RuleRole::Observed);
            let skip_observing = if has_observers && !expanded.unplanned.is_empty() {
                let refused = record_observing_pack_refusal(pack, &expanded, &mut plan);
                for _ in 0..usize::from(refused) {
                    self.parts
                        .instruments
                        .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                }
                ryo_tree::tree_read::types::Presence::Present
            } else {
                ryo_tree::tree_read::types::Presence::Absent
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

            self.parts.instruments.leave(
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

        self.parts.instruments.leave(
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

    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        let start = self.parts.instruments.enter(PlanPoint::Logical.into());
        let PreparedLogical {
            declarations,
            nodes,
            bindings,
            emits,
            subjects,
        } = self.parts.sessions.merge().build_logical_plan(plan, rules);
        let node_count = nodes.len();
        let borrowed_lists: Vec<Vec<PlanInput<'_>>> = nodes
            .iter()
            .map(|merged| merged.inputs.iter().map(borrow_input).collect())
            .collect();
        let program =
            assemble_logical_program(&declarations, &nodes, &borrowed_lists, &subjects, &emits);
        let step_map = step_nodes(bindings);
        self.parts.instruments.leave(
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
        then(&program, step_map)
    }

    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let start = self.parts.instruments.enter(PlanPoint::Judge.into());
        let result = self.judge_query(query, kinds);
        let outcome = if result.is_ok() {
            PlanOutcome::Accepted
        } else {
            PlanOutcome::Refused
        };
        self.parts
            .instruments
            .outcome(PlanPoint::Judge.into(), outcome.into());
        let rows_out = match &result {
            Ok(judged) => u64::from(judged.steps),
            Err(_) => 0,
        };
        self.parts.instruments.leave(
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

/// Build [`StepNodes`] from each binding's node identifiers in local-step order.
///
/// Two bindings can share a node in the merged plan.
///
/// ```
/// use ryo_operators::{PlanNodeId, StepNumber};
/// use ryo_plan::{lower::service::{node, step_nodes}, lower::types::BindingNumber};
///
/// let first = BindingNumber(0.into());
/// let second = BindingNumber(1.into());
/// let shared = PlanNodeId::from(0);
/// let nodes = step_nodes([(first, vec![shared]), (second, vec![shared])].into());
/// let start = StepNumber::from(0_usize);
/// assert_eq!(node(&nodes, first, start), node(&nodes, second, start));
/// ```
#[must_use = "StepNodes must be handed to the caller that resolves merged plan steps."]
pub fn step_nodes(bindings: BTreeMap<BindingNumber, Vec<PlanNodeId>>) -> StepNodes {
    StepNodes::from(StepNodesData { bindings })
}

/// Resolve the merged [`PlanNodeId`] for a binding and local step number.
///
/// # Panics
///
/// Panics if `binding` or `step` is not present in `nodes`.
#[must_use = "The resolved PlanNodeId identifies the step in the merged logical program."]
pub fn node(nodes: &StepNodes, binding: BindingNumber, step: StepNumber) -> PlanNodeId {
    let steps = std::ops::Index::index(&nodes.as_ref().bindings, &binding);
    *std::ops::Index::index(steps, usize::from(step))
}

/// Borrow the ordered [`PlanNodeId`] list for `binding`, if present in `nodes`.
#[must_use = "Remap or inspect the binding's merged node addresses."]
pub fn binding_nodes(nodes: &StepNodes, binding: BindingNumber) -> super::types::BindingNodes<'_> {
    match nodes.as_ref().bindings.get(&binding) {
        Some(list) => super::types::BindingNodes::Present(list.as_slice()),
        None => super::types::BindingNodes::Absent,
    }
}

/// Borrow the full binding-to-node map backing `nodes`.
#[must_use = "Inspect or snapshot every binding's merged node addresses."]
pub fn step_nodes_map(nodes: &StepNodes) -> &BTreeMap<BindingNumber, Vec<PlanNodeId>> {
    &nodes.as_ref().bindings
}
