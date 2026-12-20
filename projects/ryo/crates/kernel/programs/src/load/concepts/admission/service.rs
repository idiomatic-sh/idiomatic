//! Admission flags and reverse reachability coverage derived from lowered plans.
use super::interface::AdmissionServicePort;
use super::types::PathMark;
use super::types::Reachability;
use super::types::{CandidateSlot, ClassifiedCandidates};
use crate::load::concepts::catalog_parse::types::{PreRefusedRules, RuleOrderEntry};
use crate::load::constants::{ADMISSION_POINT, COVERAGE_POINT};
use crate::load::errors::RuleRefusal;
use crate::load::types::Admission;
use crate::load::types::CompactCatalog;
use crate::load::types::CompactPlannedRule;
use crate::load::types::HostFiles;
use crate::load::types::HostSlicing;
use crate::load::types::InventoryNeed;
use crate::load::types::LayoutUse;
use crate::load::types::RuleCoverage;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::RuleSlice;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::RelationName;
use ryo_table::table::types::Count;
use std::collections::{BTreeSet, HashMap};

/// Look up the [`OperatorCall`] at `step_index` inside `rule`.
fn rule_step<'a>(
    catalog: &'a CompactCatalog,
    rule: &CompactPlannedRule,
    step_index: StepNumber,
) -> Option<&'a OperatorCall> {
    let &pool_idx = rule.step_indices.get(usize::from(step_index))?;
    catalog.step_pool.get(usize::from(pool_idx))
}

/// Check whether a hosted declaration carries any `File` column.
fn host_file_keying(hosted: &[HostedRelation], number: HostedNumber) -> HostFiles {
    let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
    let keyed = hosted.get(index).is_some_and(|relation| {
        relation
            .columns
            .iter()
            .any(|column| column.kind == HostKind::File)
    });
    if keyed {
        HostFiles::Keyed
    } else {
        HostFiles::Unkeyed
    }
}

/// Check whether every `File`-bearing host base occurrence stays `PerFile` under `scopes`.
fn host_slicing_for(
    catalog: &CompactCatalog,
    planned: &CompactPlannedRule,
    hosted: &[HostedRelation],
    scopes: &[StepScope],
) -> HostSlicing {
    for (step_index, &pool_idx) in planned.step_indices.iter().enumerate() {
        if let Some(OperatorCall::Base(input)) = catalog.step_pool.get(usize::from(pool_idx))
            && let Some(relation) = catalog
                .relations
                .get(usize::try_from(u32::from(*input)).unwrap_or(usize::MAX))
            && let RelationSource::Hosted(number) = relation.source
            && host_file_keying(hosted, number) == HostFiles::Keyed
            && scopes.get(step_index) != Some(&StepScope::PerFile)
        {
            return HostSlicing::Unsliced;
        }
    }
    HostSlicing::Sliced
}

/// Return the operand step whose missing rows can change this step's output, if any.
fn absence_sensitive_operand(call: &OperatorCall) -> Option<StepNumber> {
    match call {
        OperatorCall::GroupCount(arguments) => Some(arguments.from),
        OperatorCall::GroupDigest(arguments) => Some(arguments.from),
        OperatorCall::Difference(arguments) => Some(arguments.right),
        OperatorCall::Antijoin(arguments) => Some(arguments.right),
        OperatorCall::AsOf(arguments) => Some(arguments.right),
        OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Select(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => None,
    }
}

/// Collect the direct producer step numbers consumed by one operator call.
fn step_operands(call: &OperatorCall, out: &mut Vec<StepNumber>) {
    out.clear();
    match call {
        OperatorCall::Antijoin(args) => out.extend([args.left, args.right]),
        OperatorCall::AsOf(args) => out.extend([args.left, args.right]),
        OperatorCall::Axis(args) => out.extend([args.from, args.relation, args.domain]),
        OperatorCall::Base(_) | OperatorCall::Rows(_) => {}
        OperatorCall::Capture(args) => out.push(args.from),
        OperatorCall::Closure(args) | OperatorCall::Follow(args) => out.push(args.edges),
        OperatorCall::Cycles(args) => out.push(args.edges),
        OperatorCall::Difference(args) | OperatorCall::Intersection(args) => {
            out.extend_from_slice(&args.written_inputs.0);
        }
        OperatorCall::Extend(args) => out.push(args.from),
        OperatorCall::FitsRendered(args) => out.push(args.from),
        OperatorCall::GroupCount(args) => out.push(args.from),
        OperatorCall::GroupDigest(args) => out.push(args.from),
        OperatorCall::GroupMax(args) | OperatorCall::GroupMin(args) => out.push(args.from),
        OperatorCall::GroupOrdinal(args) => out.push(args.from),
        OperatorCall::Order(args) => out.push(args.from),
        OperatorCall::OrderedDfs(args) => out.extend([args.from, args.edges]),
        OperatorCall::OrderedMatch(args) => out.extend([args.left, args.right]),
        OperatorCall::Prefixes(args) => out.push(args.from),
        OperatorCall::Project(args) => out.push(args.from),
        OperatorCall::Rank(args) => out.push(args.from),
        OperatorCall::RenderSyntax(args) => out.push(args.from),
        OperatorCall::Replace(args) => out.push(args.from),
        OperatorCall::Select(args) => {
            out.extend(args.sources.iter().map(|source| source.step));
        }
        OperatorCall::SourceMatches(args) => out.push(args.from),
        OperatorCall::SpanBetween(args) => out.push(args.from),
        OperatorCall::SpanBounds(args) => out.push(args.from),
        OperatorCall::SubtreeClass(args) => {
            out.extend([args.from, args.relation, args.labels, args.leaves]);
        }
        OperatorCall::Union(args) => {
            out.extend([args.left, args.right]);
            out.extend_from_slice(&args.extra);
        }
        OperatorCall::Words(args) => out.push(args.from),
        OperatorCall::Worklist(args) => out.extend_from_slice(&args.written_inputs.0),
    }
}

/// Sort and deduplicate relation names in canonical byte order.
fn canonical_relations(mut names: Vec<RelationName>) -> Box<[RelationName]> {
    names.sort_by(|left, right| left.as_ref().cmp(right.as_ref()));
    names.dedup();
    names.into_boxed_slice()
}

/// Build the worker descriptor used to include a rule in the load's shared prepared graph.
fn shared_plan_worker(rule: RuleOrdinal, binding: BindingNumber) -> WorkerRule {
    WorkerRule {
        rule,
        given: Vec::new(),
        binding,
        slice: BindingSlice::Ordinary,
    }
}

/// Select candidates for the merged load graph, retaining all early refusals.
#[derive(Debug)]
pub(super) struct AdmissionService<C, I> {
    /// Relation vocabulary used to identify file inventory reads.
    catalog: C,
    /// Recorder shared by the loader and its assembly operations.
    instruments: I,
}
impl<C: Catalog + Send + Sync, I: Instruments> AdmissionService<C, I> {
    /// Bind the dependencies chosen at construction.
    pub(super) fn new(catalog: C, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }
}
impl<C: Catalog + Send + Sync, I: Instruments> AdmissionServicePort for AdmissionService<C, I> {
    /// Derive a rule's admission flags from its lowered steps, scopes, slice, and hosted schema.
    fn compute_admission(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        referenced_hosts: &[HostedNumber],
        hosted: &[HostedRelation],
    ) -> Admission {
        self.instruments.measure(ADMISSION_POINT.into(), || {
            let file_cells = if referenced_hosts
                .iter()
                .any(|&number| host_file_keying(hosted, number) == HostFiles::Keyed)
            {
                HostFiles::Keyed
            } else {
                HostFiles::Unkeyed
            };
            let sliced_host = match file_cells {
                HostFiles::Unkeyed => HostSlicing::Unsliced,
                HostFiles::Keyed => host_slicing_for(catalog, planned, hosted, &planned.scopes),
            };
            let reads_inventory = planned.step_indices.iter().any(|&pool_idx| {
                if let Some(OperatorCall::Base(input)) =
                    catalog.step_pool.get(usize::from(pool_idx))
                    && let Some(relation) = catalog
                        .relations
                        .get(usize::try_from(u32::from(*input)).unwrap_or(usize::MAX))
                {
                    return relation.source == RelationSource::Catalog(Relation::FilesystemFile)
                        || relation.name.as_ref()
                            == <&str>::from(self.catalog.name(Relation::FilesystemFile));
                }
                false
            });
            let file_inventory = if reads_inventory {
                InventoryNeed::Needed
            } else {
                InventoryNeed::Unneeded
            };
            let layout = match &planned.slice {
                RuleSlice::Unsliced => LayoutUse::Unproved,
                RuleSlice::Sliced(slice) => {
                    match host_slicing_for(catalog, planned, hosted, &slice.steps) {
                        HostSlicing::Sliced => LayoutUse::Proved,
                        HostSlicing::Unsliced => LayoutUse::Unproved,
                    }
                }
            };
            Admission {
                file_cells,
                sliced_host,
                file_inventory,
                layout,
            }
        })
    }

    /// Derive reverse reachability and negative dependency coverage for one step-scope assignment.
    fn compute_coverage(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        emit_info: &PlanEmit,
        scopes: &[StepScope],
    ) -> RuleCoverage {
        self.instruments.measure(COVERAGE_POINT.into(), || {
            let step_count = planned.step_indices.len();
            let mut marks = vec![Reachability::default(); step_count];
            let emit_index = usize::from(emit_info.step);
            if let Some(mark) = marks.get_mut(emit_index) {
                mark.reached = PathMark::Present;
            }
            let emit_scope = scopes
                .get(emit_index)
                .copied()
                .unwrap_or(StepScope::PerFile);
            let mut frontiers: BTreeSet<StepNumber> = BTreeSet::new();
            let mut operands = Vec::new();

            for step_index in (0..step_count).rev() {
                if !marks
                    .get(step_index)
                    .is_some_and(|mark| mark.reached == PathMark::Present)
                {
                    continue;
                }
                let Some(call) = rule_step(catalog, planned, StepNumber::from(step_index)) else {
                    continue;
                };
                let step_scope = scopes
                    .get(step_index)
                    .copied()
                    .unwrap_or(StepScope::PerFile);
                if let Some(sensitive) = absence_sensitive_operand(call) {
                    let source_index = usize::from(sensitive);
                    if let Some(mark) = marks.get_mut(source_index) {
                        match step_scope {
                            StepScope::PerFile => mark.negative_file = PathMark::Present,
                            StepScope::CrossFile => mark.negative_project = PathMark::Present,
                        }
                    }
                }
                let here = marks.get(step_index).copied().unwrap_or_default();
                step_operands(call, &mut operands);
                for &operand in &operands {
                    let operand_index = usize::from(operand);
                    if let Some(mark) = marks.get_mut(operand_index) {
                        mark.reached = PathMark::Present;
                        if here.negative_file == PathMark::Present {
                            mark.negative_file = PathMark::Present;
                        }
                        if here.negative_project == PathMark::Present {
                            mark.negative_project = PathMark::Present;
                        }
                    }
                    let operand_scope = scopes
                        .get(operand_index)
                        .copied()
                        .unwrap_or(StepScope::PerFile);
                    if step_scope == StepScope::CrossFile && operand_scope == StepScope::PerFile {
                        let _inserted = frontiers.insert(operand);
                    }
                }
            }

            let mut reads_list = Vec::new();
            let mut neg_file_list = Vec::new();
            let mut neg_project_list = Vec::new();
            for (step_index, &pool_idx) in planned.step_indices.iter().enumerate() {
                if let Some(OperatorCall::Base(input)) =
                    catalog.step_pool.get(usize::from(pool_idx))
                    && let Some(relation) = catalog
                        .relations
                        .get(usize::try_from(u32::from(*input)).unwrap_or(usize::MAX))
                    && matches!(relation.source, RelationSource::Catalog(_))
                {
                    let mark = marks.get(step_index).copied().unwrap_or_default();
                    if mark.reached == PathMark::Present {
                        reads_list.push(relation.name.clone());
                    }
                    if mark.negative_file == PathMark::Present {
                        neg_file_list.push(relation.name.clone());
                    }
                    if mark.negative_project == PathMark::Present {
                        neg_project_list.push(relation.name.clone());
                    }
                }
            }

            RuleCoverage {
                emit: emit_scope,
                frontiers: frontiers.into_iter().collect(),
                reads: canonical_relations(reads_list),
                negative_file: canonical_relations(neg_file_list),
                negative_project: canonical_relations(neg_project_list),
            }
        })
    }

    /// Partition non-observed rules in request order into pre-refused slots and shared-plan workers.
    fn classify_load_candidates(
        &self,
        plan: &Plan,
        order: &[RuleOrderEntry],
        pre_refused: &PreRefusedRules,
    ) -> ClassifiedCandidates {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::classify_load_candidates)).into(),
            || {
                let mut unplanned_by_rule: HashMap<RuleOrdinal, PlanError> = HashMap::new();
                for unplanned in &plan.unplanned {
                    let _prev = unplanned_by_rule.insert(unplanned.rule, unplanned.reason.clone());
                }

                let mut slots = Vec::with_capacity(order.len());
                let mut workers = Vec::new();
                for item in order {
                    if item.role == RuleRole::Observed {
                        continue;
                    }
                    if let Some(pre) = pre_refused.0.get(&item.ordinal) {
                        slots.push(CandidateSlot::Refused {
                            rule: item.ordinal,
                            refusal: pre.clone(),
                        });
                    } else if let Some(reason) = unplanned_by_rule.get(&item.ordinal) {
                        slots.push(CandidateSlot::Refused {
                            rule: item.ordinal,
                            refusal: RuleRefusal::Plan(reason.clone()),
                        });
                    } else if let Some(&plan_pos) = plan.indices.get(&item.ordinal)
                        && let Some(planned) = plan.rules.get(usize::from(plan_pos))
                    {
                        match &planned.emit {
                            RuleEmit::Unwritten => slots.push(CandidateSlot::Refused {
                                rule: item.ordinal,
                                refusal: RuleRefusal::Plan(PlanError::MissingEmit),
                            }),
                            RuleEmit::Written(_) => {
                                let dense = Count::from(workers.len());
                                workers
                                    .push(shared_plan_worker(planned.rule, BindingNumber(dense)));
                                slots.push(CandidateSlot::Ready {
                                    rule: item.ordinal,
                                    plan_pos,
                                    dense,
                                });
                            }
                        }
                    } else {
                        slots.push(CandidateSlot::Refused {
                            rule: item.ordinal,
                            refusal: RuleRefusal::Plan(PlanError::MissingEmit),
                        });
                    }
                }
                ClassifiedCandidates { slots, workers }
            },
        )
    }
}
