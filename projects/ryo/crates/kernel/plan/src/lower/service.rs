//! Plan lowering, logical program merging, and query judgment service.

use crate::expansion::interface::{Expand, ExpandRequest};
use crate::expansion::service::calls;
use crate::expansion::types::{ExpandedPack, Steps, StepsInner};
use crate::kind_check::interface::KindCheck;
use crate::kind_check::types::KindVerdict;
use crate::lower::concepts::bases::service::{
    assemble_logical_program, borrow_input, catalog_owned_input, resolve_non_catalog_base,
};
use crate::lower::concepts::bases::types::{
    CatalogBaseInfo, OwnedDeclaration, OwnedInput, ResolvedWorkerBase, WorkerBaseLookup,
};
use crate::lower::concepts::cse::service::{build_widen_plan, build_wrapper_projection};
use crate::lower::concepts::cse::types::{
    RuleIndex, RuleStepKey, WidenPlan, WidenReuse, WidenedRuleMeta,
};
use crate::lower::concepts::intern::service::{
    StepInterner, failure_to_plan_error, record_observing_pack_refusal, remap_pack_relations,
};
use crate::lower::concepts::intern::types::{RelationKey, SharedPlanData};
use crate::lower::concepts::judge::service::QueryPacks;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::concepts::merge::service::{
    finish_logical_builder, finish_worker_rule, intern_merged_node, intern_merged_node_owned,
    new_logical_builder, worker_rule_scopes,
};
use crate::lower::concepts::merge::types::{LogicalBuilder, PreparedLogical};
use crate::lower::concepts::split::service::{
    StepReachability, compact_disconnected, split_rule_steps,
};
use crate::lower::concepts::split::types::SplitRuleSteps;
use crate::lower::concepts::unfold::service::BaseProjections;
use crate::lower::constants::{EDGES_COLUMNS, PLACES_COLUMNS};
use crate::lower::constants::{PlanCount, PlanOutcome, PlanPoint};
use crate::lower::errors::PlanError;
use crate::lower::interface::Lower;
use crate::lower::types::{
    BindingNumber, JudgedQuery, LowerRequest, PackPrograms, Plan, PlannedRule, RelationSource,
    RuleEmit, RuleRole, StepNodes, StepNodesData, UnplannedRule, WorkerRule,
};
use crate::partition::concepts::pushdown::service::CutFilters;
use crate::partition::interface::Partition;
use crate::partition::types::PartitionedRuleData;
use crate::passes::interface::Passes;
use crate::typing::interface::Typing;
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_operators::{
    LogicalProgram, OperatorCall, OperatorCatalog, PlanInput, PlanNodeId, RelationInput,
    RuleOrdinal, StepNumber, StepScope,
};
use ryo_relations::{Catalog, KindVocabularies, Relation, TreeReading};
use ryo_ryoql::{CheckError, CheckedQuery};
use ryo_table::{Count, NameText};
use std::collections::{BTreeMap, HashMap};

/// Collaborator environment required to construct [`LowerService`].
pub trait LowerEnv: Send + Sync {
    /// Relations' catalog used by lowering and logical merging.
    type Catalog: Catalog + Send + Sync;
    /// Operators' catalog used to compute step inputs and output shapes.
    type Operators: OperatorCatalog + Send + Sync;
    /// Pack expansion seam.
    type Expand: Expand;
    /// Syntax kind check seam.
    type KindCheck: KindCheck;
    /// Typed query checking seam run by `judge`.
    type Typing: Typing;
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
    /// Relations' catalog.
    pub catalog: E::Catalog,
    /// Operators' catalog.
    pub operators: E::Operators,
    /// Pack expansion seam.
    pub expand: E::Expand,
    /// Syntax kind check seam.
    pub kind_check: E::KindCheck,
    /// Typed query checking seam.
    pub typing: E::Typing,
    /// Marking passes seam.
    pub passes: E::Passes,
    /// Partition seam.
    pub partition: E::Partition,
    /// Measuring adapter.
    pub instruments: E::Instruments,
}

/// Borrowed context passed to [`LowerService::finish_pack_rules`].
#[derive(Clone, Copy)]
struct PackFinishInput<'a> {
    /// Original pack programs.
    pack: &'a PackPrograms,
    /// Expanded pack steps and rule records.
    expanded: &'a ExpandedPack,
    /// Syntax kind vocabularies for kind checking.
    kinds: &'a KindVocabularies,
    /// Optional native unique-key column name per admitted plan relation.
    unique_keys: &'a [Option<NameText<'static>>],
    /// Whether rules that declare observations should be skipped after a pack-level refusal.
    skip_observing: ryo_tree::Presence,
}

/// Concrete [`Lower`] service holding its eight injected collaborators.
#[derive(Debug)]
pub struct LowerService<E: LowerEnv> {
    /// Relations' catalog.
    catalog: E::Catalog,
    /// Operators' catalog.
    operators: E::Operators,
    /// Pack expansion seam.
    expand: E::Expand,
    /// Syntax kind check seam.
    kind_check: E::KindCheck,
    /// Typed query checking seam.
    typing: E::Typing,
    /// Marking passes seam.
    passes: E::Passes,
    /// Partition seam.
    partition: E::Partition,
    /// Unfold one-to-one projections before interning each batch of steps.
    projections: BaseProjections<E::Instruments>,
    /// Intern literals and normalize select aliases for a batch of steps.
    interner: StepInterner<E::Instruments>,
    /// Push file-local filters before partitioning.
    cut_filters: CutFilters<E::Instruments>,
    /// Count the distinct dependencies of each emitted result.
    reachability: StepReachability<E::Instruments>,
    /// Assemble the declarations, parameters and program of a standalone query.
    query_packs: QueryPacks<E::Instruments>,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E: LowerEnv> LowerService<E> {
    /// Construct the plan service from its eight injected collaborators.
    #[must_use = "Constructing LowerService has no effect unless the service is used."]
    pub fn new(
        LowerParts {
            catalog,
            operators,
            expand,
            kind_check,
            typing,
            passes,
            partition,
            instruments,
        }: LowerParts<E>,
    ) -> Self {
        Self {
            catalog,
            operators,
            expand,
            kind_check,
            typing,
            passes,
            partition,
            projections: BaseProjections::new(instruments.clone()),
            interner: StepInterner::new(instruments.clone()),
            cut_filters: CutFilters::new(instruments.clone()),
            reachability: StepReachability::new(instruments.clone()),
            query_packs: QueryPacks::new(instruments.clone()),
            instruments,
        }
    }

    /// Normalize both newly marked packs and rewritten rule steps before partitioning.
    fn normalize_steps(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        keys: &[Option<NameText<'static>>],
        shared: &mut SharedPlanData,
    ) {
        self.projections
            .unfold_base_projections(steps, &plan.relations, keys);
        let inner = steps.as_mut();
        self.interner
            .intern_steps(shared, &mut inner.calls, &inner.shapes);
    }

    /// Split, kind-check, push cut filters, and partition every emitting rule of a pack.
    fn finish_pack_rules(
        &self,
        input: PackFinishInput<'_>,
        shared_data: &mut SharedPlanData,
        plan: &mut Plan,
    ) {
        let PackFinishInput {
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
        plan.rules.reserve(emitting_count);
        plan.indices.reserve(emitting_count);
        let single_rule_pack = emitting_count == 1;

        for rule in &expanded.rules {
            if rule.role != RuleRole::Emits
                || (skip_observing == ryo_tree::Presence::Present && is_observing(rule.ordinal))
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
                self.kind_check
                    .check(calls(&rule_steps), &plan.relations, kinds)
            {
                self.instruments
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
                == ryo_tree::Presence::Present
            {
                self.normalize_steps(&mut rule_steps, plan, unique_keys, shared_data);
                let compacted = split_rule_steps(&rule_steps, rule.ordinal, &rule_emit);
                rule_steps = compacted.steps;
                rule_emit = compacted.emit;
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

    /// Look up native unique key column names for each relation in `relations`.
    fn collect_unique_keys(
        &self,
        relations: &[crate::lower::types::PlanRelation],
    ) -> Vec<Option<NameText<'static>>> {
        relations
            .iter()
            .map(|relation| match relation.source {
                RelationSource::Catalog(rel) => match self.catalog.tree_reading(rel) {
                    TreeReading::Nodes => self.catalog.columns(rel).first().map(|&col| {
                        let col_name: &'static str = self.catalog.column_name(col).into();
                        NameText::from(col_name)
                    }),
                    TreeReading::Edges => EDGES_COLUMNS.get(1_usize).copied(),
                    TreeReading::Places => PLACES_COLUMNS.first().copied(),
                    TreeReading::TokenLinks | TreeReading::Filled => None,
                },
                RelationSource::Declared
                | RelationSource::Hosted(_)
                | RelationSource::Observation(_) => None,
            })
            .collect()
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

    /// Collect per-rule consumer lists and resolved base inputs for cross-rule projection widening.
    fn collect_widened_rule_metas(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
    ) -> Vec<WidenedRuleMeta> {
        let mut rule_metas = Vec::with_capacity(rules.len());
        for worker_rule in rules {
            let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
                rule_metas.push(WidenedRuleMeta::default());
                continue;
            };
            let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
                rule_metas.push(WidenedRuleMeta::default());
                continue;
            };
            let mut consumers: Vec<Vec<StepNumber>> = vec![Vec::new(); planned.steps.len()];
            let mut bases: FxHashMap<StepNumber, ResolvedWorkerBase> = FxHashMap::default();
            for (step_pos, step_call) in planned.steps.iter().enumerate() {
                let step_num = StepNumber::from(step_pos);
                if let OperatorCall::Base(rel_input) = step_call {
                    let resolved = self.resolve_worker_base(plan, worker_rule, *rel_input);
                    let _prev = bases.insert(step_num, resolved);
                    continue;
                }
                for src_step in self.operators.inputs(step_call).0 {
                    if let Some(list) = consumers.get_mut(usize::from(src_step)) {
                        list.push(step_num);
                    }
                }
            }
            rule_metas.push(WidenedRuleMeta { consumers, bases });
        }
        rule_metas
    }

    /// Reports whether `rules` contain at least two `Select` steps eligible for cross-rule widening.
    fn has_multiple_selects(plan: &Plan, rules: &[WorkerRule]) -> ryo_tree::Presence {
        let mut select_steps: usize = 0;
        for worker_rule in rules {
            let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
                continue;
            };
            let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
                continue;
            };
            for step_call in &planned.steps {
                if matches!(step_call, OperatorCall::Select(_)) {
                    select_steps += 1;
                    if select_steps >= 2 {
                        return ryo_tree::Presence::Present;
                    }
                }
            }
        }
        ryo_tree::Presence::Absent
    }

    /// Build the merged logical graph for `rules` over `plan`.
    fn build_logical_plan<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        let (mut rule_metas, widen_plan) =
            if Self::has_multiple_selects(plan, rules) == ryo_tree::Presence::Present {
                let metas = self.collect_widened_rule_metas(plan, rules);
                let widen = build_widen_plan(plan, rules, &metas);
                (metas, widen)
            } else {
                (Vec::new(), WidenPlan::default())
            };
        let mut builder = new_logical_builder();
        for (dense_idx, worker_rule) in rules.iter().enumerate() {
            let resolved_bases = rule_metas.get_mut(dense_idx).map(|meta| &mut meta.bases);
            self.merge_worker_rule(
                &mut builder,
                plan,
                &widen_plan,
                resolved_bases,
                RuleIndex(dense_idx),
                worker_rule,
            );
        }
        finish_logical_builder(builder)
    }

    /// Merge one [`WorkerRule`] into `builder`.
    fn merge_worker_rule<'p>(
        &self,
        builder: &mut LogicalBuilder<'p>,
        plan: &'p Plan,
        widen_plan: &WidenPlan,
        mut resolved_bases: Option<&mut FxHashMap<StepNumber, ResolvedWorkerBase>>,
        rule_index: RuleIndex,
        worker_rule: &WorkerRule,
    ) {
        let dense_ordinal = RuleOrdinal::from(u32::try_from(rule_index.0).unwrap_or(u32::MAX));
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
            let step_key = RuleStepKey {
                rule: rule_index,
                step: StepNumber::from(step_idx),
            };
            if let Some(action) = widen_plan.actions.get(&step_key)
                && let Some(&base_node) = local_nodes.get(usize::from(action.base_step))
                && let Some(group) = widen_plan.groups.get(action.group_index.0)
            {
                let widened_id = intern_merged_node_owned(
                    builder,
                    group.widened_call.clone(),
                    vec![OwnedInput::Node(base_node)],
                    scope,
                );
                let step_node = match action.reuse {
                    WidenReuse::Direct => widened_id,
                    WidenReuse::Project => {
                        if let OperatorCall::Select(orig_select) = call
                            && let Some(wrapper) = build_wrapper_projection(orig_select)
                        {
                            intern_merged_node_owned(
                                builder,
                                wrapper,
                                vec![OwnedInput::Node(widened_id)],
                                scope,
                            )
                        } else {
                            widened_id
                        }
                    }
                };
                local_nodes.push(step_node);
                continue;
            }
            let inputs = if let OperatorCall::Base(rel_input) = call {
                let resolved = resolved_bases
                    .as_deref_mut()
                    .and_then(|bases| bases.remove(&StepNumber::from(step_idx)))
                    .unwrap_or_else(|| self.resolve_worker_base(plan, worker_rule, *rel_input));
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
        let typed = self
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
        let mut expanded = self.expand.expand(ExpandRequest {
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
        if !kinds.0.is_empty()
            && let KindVerdict::Unknown(unknown) =
                self.kind_check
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

            let mut expanded = self.expand.expand(ExpandRequest {
                pack,
                hosted: request.hosted,
                declared: request.declared,
                bound_observations: &[],
            });
            remap_pack_relations(&mut expanded, &mut plan.relations, &mut relation_map);
            self.passes.mark(&mut expanded.steps);
            let unique_keys = self.collect_unique_keys(&plan.relations);
            self.normalize_steps(&mut expanded.steps, &plan, &unique_keys, &mut shared_data);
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
                    self.instruments
                        .outcome(PlanPoint::Lower.into(), PlanOutcome::Refused.into());
                }
                ryo_tree::Presence::Present
            } else {
                ryo_tree::Presence::Absent
            };
            self.finish_pack_rules(
                PackFinishInput {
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
