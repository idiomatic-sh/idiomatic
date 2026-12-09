//! Plan lowering, logical program merging, and query judgment service.

use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::{ExpandedPack, StepsInner};
use crate::kind_check::interface::KindCheck as _;
use crate::kind_check::service::KindCheckService;
use crate::kind_check::types::KindVerdict;
use crate::lower::concepts::bases::service::{
    assemble_logical_program, borrow_input, catalog_owned_input, resolve_non_catalog_base,
};
use crate::lower::concepts::bases::types::{
    CatalogBaseInfo, OwnedDeclaration, OwnedInput, ResolvedWorkerBase, WorkerBaseLookup,
};
use crate::lower::concepts::intern::service::{
    failure_to_plan_error, intern_steps, record_observing_pack_refusal, remap_pack_relations,
};
use crate::lower::concepts::intern::types::{RelationKey, SharedPlanData};
use crate::lower::concepts::judge::service::build_judge_pack;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::concepts::merge::service::{
    finish_logical_builder, finish_worker_rule, intern_merged_node, new_logical_builder,
    worker_rule_scopes,
};
use crate::lower::concepts::merge::types::{LogicalBuilder, PreparedLogical};
use crate::lower::concepts::split::service::{count_reachable_steps, split_rule_steps};
use crate::lower::concepts::split::types::SplitRuleSteps;
use crate::lower::constants::{PlanCount, PlanOutcome, PlanPoint};
use crate::lower::errors::PlanError;
use crate::lower::interface::Lower;
use crate::lower::types::{
    BindingNumber, JudgedQuery, LowerRequest, PackPrograms, Plan, PlannedRule, RuleEmit, RuleRole,
    StepNodes, StepNodesData, UnplannedRule, WorkerRule,
};
use crate::partition::interface::Partition;
use crate::partition::types::PartitionedRuleData;
use crate::passes::interface::Passes;
use crate::typing::interface::Typing as _;
use crate::typing::service::TypingService;
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_operators::{
    Compare, LogicalProgram, OperatorCall, OperatorCatalog, PlanInput, PlanNodeId, RelationInput,
    RuleOrdinal, StepNumber, StepScope,
};
use ryo_relations::{Catalog, Description, KindVocabularies, Relation, Terms, TreeReading};
use ryo_ryoql::{CheckError, CheckedQuery};
use ryo_table::Count;
use std::collections::{BTreeMap, HashMap};

/// Collaborator environment required to construct [`LowerService`].
pub trait LowerEnv: Send + Sync {
    /// Operators' comparison binder used by kind checks.
    type Compare: Compare + Send + Sync;
    /// Relations' catalog used by lowering, kind checks, and logical merging.
    type Catalog: Catalog + Send + Sync;
    /// Relations' column vocabulary descriptions used by `judge`.
    type Description: Description + Send + Sync;
    /// Relations' closed word sets and owners used by `judge`.
    type Terms: Terms + Send + Sync;
    /// Operators' catalog used to compute step inputs and output shapes.
    type Operators: OperatorCatalog + Send + Sync;
    /// Marking passes run over expanded steps.
    type Passes: Passes;
    /// Cut analysis run over each planned rule.
    type Partition: Partition;
    /// Measuring adapter injected from the composition root.
    type Instruments: Instruments;
}

/// Collaborator bundle passed to [`LowerService::new`].
#[derive(Debug)]
pub struct LowerParts<E: LowerEnv> {
    /// Operators' comparison binder.
    pub compare: E::Compare,
    /// Relations' catalog.
    pub catalog: E::Catalog,
    /// Relations' column descriptions.
    pub description: E::Description,
    /// Relations' closed vocabulary terms.
    pub terms: E::Terms,
    /// Operators' catalog.
    pub operators: E::Operators,
    /// Marking passes seam.
    pub passes: E::Passes,
    /// Partition seam.
    pub partition: E::Partition,
    /// Measuring adapter.
    pub instruments: E::Instruments,
}

/// Concrete [`Lower`] service holding its eight injected collaborators.
#[derive(Debug)]
pub struct LowerService<E: LowerEnv> {
    /// Operators' comparison binder.
    compare: E::Compare,
    /// Relations' catalog.
    catalog: E::Catalog,
    /// Relations' column descriptions.
    description: E::Description,
    /// Relations' closed vocabulary terms.
    terms: E::Terms,
    /// Operators' catalog.
    operators: E::Operators,
    /// Marking passes seam.
    passes: E::Passes,
    /// Partition seam.
    partition: E::Partition,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E: LowerEnv> LowerService<E> {
    /// Construct the plan service from its eight injected collaborators.
    #[must_use = "Constructing LowerService has no effect unless the service is used."]
    pub fn new(
        LowerParts {
            compare,
            catalog,
            description,
            terms,
            operators,
            passes,
            partition,
            instruments,
        }: LowerParts<E>,
    ) -> Self {
        Self {
            compare,
            catalog,
            description,
            terms,
            operators,
            passes,
            partition,
            instruments,
        }
    }

    /// Split, kind-check, and partition every emitting rule of a pack.
    fn finish_pack_rules(
        &self,
        pack: &PackPrograms,
        expanded: &ExpandedPack,
        kinds: &KindVocabularies,
        plan: &mut Plan,
        skip_observing: ryo_tree::Presence,
    ) {
        let is_observing = |ordinal| {
            pack.rules.iter().any(|rule| {
                rule.ordinal == ordinal
                    && rule.role == RuleRole::Emits
                    && !rule.context.observations.is_empty()
            })
        };
        for failed in &expanded.unplanned {
            if failed.role != RuleRole::Emits
                || (skip_observing == ryo_tree::Presence::Present && is_observing(failed.ordinal))
            {
                continue;
            }
            let error = failure_to_plan_error(&failed.failure);
            self.instruments
                .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
            plan.unplanned.push(UnplannedRule {
                rule: failed.ordinal,
                reason: error,
            });
        }
        let emitting_count = pack
            .rules
            .iter()
            .filter(|rule| rule.role == RuleRole::Emits)
            .count();
        let single_rule_pack = emitting_count == 1;
        let kind_checker =
            KindCheckService::new(&self.catalog, &self.compare, self.instruments.clone());

        for rule in &expanded.rules {
            if rule.role != RuleRole::Emits
                || (skip_observing == ryo_tree::Presence::Present && is_observing(rule.ordinal))
            {
                continue;
            }
            let SplitRuleSteps {
                steps: rule_steps,
                emit: rule_emit,
            } = if single_rule_pack {
                SplitRuleSteps {
                    steps: expanded.steps.clone(),
                    emit: rule.emit.clone(),
                }
            } else {
                split_rule_steps(&expanded.steps, rule.ordinal, &rule.emit)
            };
            if let KindVerdict::Unknown(unknown) =
                kind_checker.check(calls(&rule_steps), &plan.relations, kinds)
            {
                self.instruments
                    .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                plan.unplanned.push(UnplannedRule {
                    rule: rule.ordinal,
                    reason: PlanError::UnknownKind(unknown),
                });
                continue;
            }
            let PartitionedRuleData { cut, slice, scopes } =
                PartitionedRuleData::from(self.partition.cut(&rule_steps, rule.ordinal));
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

    /// Look up catalog base metadata for one built-in relation.
    fn catalog_base_info(&self, relation: Relation) -> CatalogBaseInfo {
        let reading = self.catalog.tree_reading(relation);
        let node_columns = if reading == TreeReading::Nodes {
            self.catalog
                .columns(relation)
                .iter()
                .map(|&col| self.catalog.column_name(col))
                .collect()
        } else {
            Vec::new()
        };
        CatalogBaseInfo {
            slot: self.catalog.number_of(relation),
            reading,
            node_columns,
        }
    }

    /// Resolve one `Base(rel_input)` for `worker_rule` into its [`ResolvedWorkerBase`].
    fn resolve_worker_base(
        &self,
        plan: &Plan,
        worker_rule: &WorkerRule,
        rel_input: RelationInput,
    ) -> ResolvedWorkerBase {
        match resolve_non_catalog_base(plan, worker_rule, rel_input) {
            WorkerBaseLookup::Resolved(resolved) => resolved,
            WorkerBaseLookup::Catalog { relation, shape } => {
                let info = self.catalog_base_info(relation);
                let owned = catalog_owned_input(rel_input, relation, &shape, &info);
                ResolvedWorkerBase { owned, shape }
            }
        }
    }

    /// Build the merged logical graph for `rules` over `plan`.
    fn build_logical_plan<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        let mut builder = new_logical_builder();
        for (dense_idx, worker_rule) in rules.iter().enumerate() {
            let dense_ordinal = RuleOrdinal::from(u32::try_from(dense_idx).unwrap_or(u32::MAX));
            self.merge_worker_rule(&mut builder, plan, dense_ordinal, worker_rule);
        }
        finish_logical_builder(builder)
    }

    /// Merge one [`WorkerRule`] into `builder`.
    fn merge_worker_rule<'p>(
        &self,
        builder: &mut LogicalBuilder<'p>,
        plan: &'p Plan,
        dense_ordinal: RuleOrdinal,
        worker_rule: &WorkerRule,
    ) {
        let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
            return;
        };
        let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
            return;
        };
        let step_scopes = worker_rule_scopes(worker_rule, planned);
        let mut local_nodes: Vec<PlanNodeId> = Vec::with_capacity(planned.steps.len());

        for (step_idx, call) in planned.steps.iter().enumerate() {
            let scope = step_scopes
                .get(step_idx)
                .copied()
                .unwrap_or(StepScope::CrossFile);
            let inputs = if let OperatorCall::Base(rel_input) = call {
                let resolved = self.resolve_worker_base(plan, worker_rule, *rel_input);
                if builder.declared_set.insert(resolved.owned.clone()) {
                    builder.declarations.push(OwnedDeclaration {
                        input: resolved.owned.clone(),
                        shape: resolved.shape,
                    });
                }
                vec![resolved.owned]
            } else {
                self.operators
                    .inputs(call)
                    .0
                    .into_iter()
                    .filter_map(|src| {
                        local_nodes
                            .get(usize::from(src))
                            .copied()
                            .map(OwnedInput::Node)
                    })
                    .collect()
            };
            local_nodes.push(intern_merged_node(builder, call, inputs, scope));
        }

        finish_worker_rule(builder, dense_ordinal, worker_rule, planned, local_nodes);
    }

    /// Execute `judge` priority: typed checks -> lowering/admission/emit -> kind check.
    fn judge_query(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let typing = TypingService::new(
            &self.catalog,
            &self.description,
            &self.terms,
            self.instruments.clone(),
        );
        let typed = typing
            .check(query)
            .map_err(|fault| PlanError::Refused(CheckError::from(*fault)))?;

        if !query.observations.is_empty() {
            return Ok(JudgedQuery {
                steps: typed.steps,
                headings: typed.headings,
            });
        }

        let JudgePack { pack, declared } = build_judge_pack(query);
        let expansion =
            ExpansionService::new(&self.catalog, &self.operators, self.instruments.clone());
        let mut expanded = expansion.expand(ExpandRequest {
            pack: &pack,
            hosted: &query.hosted,
            declared: &declared,
            bound_observations: &query.observations,
        });
        if let Some(failed) = expanded.unplanned.first() {
            return Err(failure_to_plan_error(&failed.failure));
        }
        self.passes.mark(&mut expanded.steps);
        let Some(RuleEmit::Written(written_emit)) = expanded.rules.first().map(|rule| &rule.emit)
        else {
            return Err(PlanError::MissingEmit);
        };
        if !kinds.0.is_empty() {
            let kind_checker =
                KindCheckService::new(&self.catalog, &self.compare, self.instruments.clone());
            if let KindVerdict::Unknown(unknown) =
                kind_checker.check(calls(&expanded.steps), &expanded.relations, kinds)
            {
                return Err(PlanError::UnknownKind(unknown));
            }
        }
        let steps = count_reachable_steps(&expanded.steps, written_emit.step);
        Ok(JudgedQuery {
            steps,
            headings: typed.headings,
        })
    }
}

impl<E: LowerEnv> Lower for LowerService<E> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        let lower_start = self.instruments.enter(PlanPoint::Lower.into());
        let mut plan = Plan {
            relations: Vec::new(),
            rules: Vec::new(),
            unplanned: Vec::new(),
            indices: HashMap::new(),
        };
        let mut relation_map: FxHashMap<RelationKey, RelationInput> = FxHashMap::default();
        let mut shared_data = SharedPlanData::default();
        let mut total_emitting = 0_usize;

        for pack in request.packs {
            let pack_start = self.instruments.enter(PlanPoint::LowerPack.into());
            let emitting_in_pack = pack
                .rules
                .iter()
                .filter(|rule| rule.role == RuleRole::Emits)
                .count();
            total_emitting += emitting_in_pack;

            let expansion =
                ExpansionService::new(&self.catalog, &self.operators, self.instruments.clone());
            let mut expanded = expansion.expand(ExpandRequest {
                pack,
                hosted: request.hosted,
                declared: request.declared,
                bound_observations: &[],
            });
            remap_pack_relations(&mut expanded, &mut plan.relations, &mut relation_map);
            self.passes.mark(&mut expanded.steps);
            intern_steps(&mut shared_data, &mut expanded.steps.as_mut().calls);

            let pack_steps = expanded.steps.as_ref().calls.len();
            let has_observers = pack
                .rules
                .iter()
                .any(|rule| rule.role == RuleRole::Observed);
            if has_observers && !expanded.unplanned.is_empty() {
                let refused = record_observing_pack_refusal(pack, &expanded, &mut plan);
                for _ in 0..usize::from(refused) {
                    self.instruments
                        .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                }
                self.finish_pack_rules(
                    pack,
                    &expanded,
                    request.kinds,
                    &mut plan,
                    ryo_tree::Presence::Present,
                );
            } else {
                self.finish_pack_rules(
                    pack,
                    &expanded,
                    request.kinds,
                    &mut plan,
                    ryo_tree::Presence::Absent,
                );
            }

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

    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        let start = self.instruments.enter(PlanPoint::Logical.into());
        let PreparedLogical {
            declarations,
            nodes,
            bindings,
            emits,
            subjects,
        } = self.build_logical_plan(plan, rules);
        let node_count = nodes.len();
        let borrowed_lists: Vec<Vec<PlanInput<'_>>> = nodes
            .iter()
            .map(|merged| merged.inputs.iter().map(borrow_input).collect())
            .collect();
        let program =
            assemble_logical_program(&declarations, &nodes, &borrowed_lists, &subjects, &emits);
        let step_map = step_nodes(bindings);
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
        then(&program, step_map)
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

/// Build [`StepNodes`] from each binding's node identifiers in local-step order.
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
