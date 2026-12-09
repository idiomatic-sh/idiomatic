//! Plan lowering, logical program merging, and query judgment service.

use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::{ExpandedPack, ExpansionAccess, StepsInner};
use crate::kind_check::interface::{KindCheck as _, KindCheckContext};
use crate::kind_check::service::KindCheckService;
use crate::kind_check::types::KindVerdict;
use crate::lower::concepts::bases::service::{assemble_logical_program, borrow_input};
use crate::lower::concepts::bases::types::CatalogBaseInfo;
use crate::lower::concepts::intern::service::{
    failure_to_plan_error, intern_steps, record_observing_pack_refusal, remap_pack_relations,
};
use crate::lower::concepts::intern::types::{RelationKey, SharedPlanData};
use crate::lower::concepts::judge::service::build_judge_pack;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::concepts::merge::service::build_logical_plan;
use crate::lower::concepts::merge::types::PreparedLogical;
use crate::lower::concepts::split::service::{count_reachable_steps, split_rule_steps};
use crate::lower::concepts::split::types::SplitRuleSteps;
use crate::lower::constants::{ACCEPTED, PlanPoint, REFUSED, ROWS_IN, ROWS_OUT};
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
use crate::typing::types::TypingAccess;
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_operators::{
    BoundComparison, Compare, Function, LogicalProgram, OperatorCatalog, OperatorFault, PlanInput,
    PlanNodeId, RelationInput, StepNumber,
};
use ryo_relations::{Catalog, Description, KindVocabularies, Relation, Terms, TreeReading};
use ryo_ryoql::{CheckError, CheckedQuery};
use ryo_symbols::TextBytes;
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
    // ignore: idiomatic.arch/no-lint-suppressions - Form B LowerEnv constructor injects the 8 collaborators required by domain/plan/api.txt and domain-operations
    #[expect(
        clippy::too_many_arguments,
        reason = "LowerService::new injects the eight domain collaborators required by the plan API contract."
    )]
    #[must_use = "Constructing LowerService has no effect unless the service is used."]
    pub fn new(
        compare: E::Compare,
        catalog: E::Catalog,
        description: E::Description,
        terms: E::Terms,
        operators: E::Operators,
        passes: E::Passes,
        partition: E::Partition,
        instruments: E::Instruments,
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
            self.instruments.outcome(PlanPoint::Lower.into(), REFUSED);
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
        let kind_checker = KindCheckService::new(self.instruments.clone());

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
                split_rule_steps(&expanded.steps, rule.ordinal, &rule.emit, &|call| {
                    self.operators.inputs(call)
                })
            };
            if let KindVerdict::Unknown(unknown) =
                kind_checker.check(calls(&rule_steps), &plan.relations, kinds, self)
            {
                self.instruments.outcome(PlanPoint::Lower.into(), REFUSED);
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
            self.instruments.outcome(PlanPoint::Lower.into(), ACCEPTED);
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

    /// Execute `judge` priority: typed checks -> lowering/admission/emit -> kind check.
    fn judge_query(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let typing = TypingService::new(self.instruments.clone());
        let typing_access = TypingAccess {
            catalog: &self.catalog,
            description: &self.description,
            terms: &self.terms,
        };
        let typed = typing
            .check(query, &typing_access)
            .map_err(|fault| PlanError::Refused(CheckError::from(*fault)))?;

        if !query.observations.is_empty() {
            return Ok(JudgedQuery {
                steps: typed.steps,
                headings: typed.headings,
            });
        }

        let JudgePack { pack, declared } = build_judge_pack(query);
        let expansion = ExpansionService::new(self.instruments.clone());
        let access = ExpansionAccess {
            catalog: &self.catalog,
            operators: &self.operators,
        };
        let mut expanded = expansion.expand(ExpandRequest {
            pack: &pack,
            context: &access,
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
            let kind_checker = KindCheckService::new(self.instruments.clone());
            if let KindVerdict::Unknown(unknown) =
                kind_checker.check(calls(&expanded.steps), &expanded.relations, kinds, self)
            {
                return Err(PlanError::UnknownKind(unknown));
            }
        }
        let steps = count_reachable_steps(calls(&expanded.steps), written_emit.step, &|call| {
            self.operators.inputs(call)
        });
        Ok(JudgedQuery {
            steps,
            headings: typed.headings,
        })
    }
}

impl<E> KindCheckContext for LowerService<E>
where
    E: LowerEnv,
{
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.catalog.tree_reading(relation)
    }

    fn bind_comparison(
        &self,
        function: Function,
        pattern: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.compare.bind(function, pattern)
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

            let expansion = ExpansionService::new(self.instruments.clone());
            let access = ExpansionAccess {
                catalog: &self.catalog,
                operators: &self.operators,
            };
            let mut expanded = expansion.expand(ExpandRequest {
                pack,
                context: &access,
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
                    self.instruments.outcome(PlanPoint::Lower.into(), REFUSED);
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
                        name: ROWS_IN,
                        value: u64::try_from(pack.rules.len()).unwrap_or(u64::MAX).into(),
                    },
                    MeasurementCount {
                        name: ROWS_OUT,
                        value: u64::try_from(pack_steps).unwrap_or(u64::MAX).into(),
                    },
                ],
            );
        }

        self.instruments.leave(
            lower_start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(total_emitting).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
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
        } = build_logical_plan(
            plan,
            rules,
            &|relation| self.catalog_base_info(relation),
            &|call| self.operators.inputs(call),
        );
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
                    name: ROWS_IN,
                    value: u64::try_from(rules.len()).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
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
        let outcome = if result.is_ok() { ACCEPTED } else { REFUSED };
        self.instruments.outcome(PlanPoint::Judge.into(), outcome);
        let rows_out = match &result {
            Ok(judged) => u64::from(judged.steps),
            Err(_) => 0,
        };
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(query.linked.steps.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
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
