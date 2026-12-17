//! Propagates uncertainty from incomplete inputs, withholds uncertain negative/group outputs,
//! excludes affected right partitions before `as-of` ranking, and detects covered-empty emits.
use super::interface::{CompletenessServicePort, RestrictionServicePort};
use super::types::{CompletenessPoint, IncompleteRead, IncompleteScope};
use crate::scan::constants::NULL_WORD;
use crate::scan::types::PartialRead;
use crate::scan::types::ScanPoint;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::completeness::interface::CompletenessServicePort as Classifier;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::file_run::interface::FileRunServicePort as _;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
use ryo_relations::description::types::RelationName;

use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort as Run;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run::types::RunPhase;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::cells::types::FileId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeSet;

#[cfg(test)]
use ryo_operators::prepare::types::Gate;

/// Whether a plan node is proved empty from independently complete empty bases.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmptinessProof {
    /// Proved empty solely from complete empty inputs.
    ProvedEmpty,
    /// Not proved empty from complete empty inputs.
    NotProved,
}

/// Determine when uncertain input changes a step's result.
#[derive(Clone, Debug)]
pub(super) struct CompletenessService<I> {
    /// Worker recorder for the classification operation.
    instruments: I,
}

impl<I: Instruments> CompletenessService<I> {
    /// Bind the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Classifier for CompletenessService<I> {
    fn sensitivity_of(&self, name: OperatorName) -> AbsenceSensitivity {
        self.instruments
            .measure(CompletenessPoint::Sensitivity.into(), || match name {
                OperatorName::AsOf => AbsenceSensitivity::OrderedRight(Count::from(1_usize)),
                OperatorName::Antijoin | OperatorName::Difference => {
                    AbsenceSensitivity::WithholdInput(Count::from(1_usize))
                }
                OperatorName::GroupCount | OperatorName::GroupDigest => {
                    AbsenceSensitivity::WithholdInput(Count::from(0_usize))
                }
                OperatorName::Axis
                | OperatorName::Base
                | OperatorName::Capture
                | OperatorName::Closure
                | OperatorName::Cycles
                | OperatorName::Extend
                | OperatorName::FitsRendered
                | OperatorName::Follow
                | OperatorName::GroupMax
                | OperatorName::GroupMin
                | OperatorName::GroupOrdinal
                | OperatorName::Intersection
                | OperatorName::Join
                | OperatorName::Order
                | OperatorName::OrderedDfs
                | OperatorName::OrderedMatch
                | OperatorName::Prefixes
                | OperatorName::Project
                | OperatorName::Rank
                | OperatorName::RenderSyntax
                | OperatorName::Replace
                | OperatorName::Rows
                | OperatorName::Select
                | OperatorName::SourceMatches
                | OperatorName::SpanBetween
                | OperatorName::SpanBounds
                | OperatorName::SubtreeClass
                | OperatorName::Union
                | OperatorName::Words
                | OperatorName::Worklist => AbsenceSensitivity::Monotonic,
            })
    }
}

impl<I: Instruments> CompletenessServicePort for CompletenessService<I> {
    type Restriction<'a, S, R, Op, Input, Context>
        = RestrictionReader<'a, R, Self, Op, Input, Context>
    where
        Self: 'a,
        S: Tables,
        R: Run<S> + 'a,
        Op: OperatorCatalog + 'a,
        Input: PlanInputs<S> + 'a,
        Context: Resources + 'a;
    /// Collects project-layout and declared named partial reads relevant to one enabled binding.
    ///
    /// Catalog relation partials from `FileFactCache` are NOT pre-attached here; they are attributed
    /// dynamically per binding in `RuleEvalService` only for catalog relations that this binding
    /// actually demands during evaluation, so enabling an unrelated rule cannot alter outcomes.
    fn collect_rule_partials<'a>(
        &self,
        bound: &BoundPrograms,
        binding_num: BindingNumber,
        layout_partials: &[PartialRead],
        named: impl Iterator<Item = (&'a RelationName, &'a PartialRead)>,
    ) -> Vec<PartialRead> {
        let start = self.instruments.enter(ScanPoint::RuleCoverage.into());
        let mut partials = layout_partials.to_vec();
        let mut named = named.peekable();
        if named.peek().is_some() {
            let selected = BoundReadsView::from((bound, binding_num)).0;
            for (relation, partial) in named {
                if match selected {
                    Ok(reads) => reads.declared.contains(relation),
                    Err(_) => true,
                } {
                    partials.push(partial.clone());
                }
            }
        }
        self.instruments.leave(start, &[]);
        partials
    }
}

/// Exclusive worker frame used during a single restricted evaluation.
pub(super) struct RestrictionReader<'a, R, P, Op, Input, Context> {
    runner: &'a mut R,
    operators: &'a Op,
    classifier: &'a P,
    inputs: &'a mut Input,
    resources: &'a mut Context,
}

impl<'a, R, P, Op, Input, Context> RestrictionReader<'a, R, P, Op, Input, Context> {
    /// Bind the worker and both file ports as one restriction.
    pub(super) fn with(
        classifier: &'a P,
        runner: &'a mut R,
        operators: &'a Op,
        inputs: &'a mut Input,
        resources: &'a mut Context,
    ) -> Self {
        Self {
            classifier,
            runner,
            operators,
            inputs,
            resources,
        }
    }
}

impl<'a, R, P, Op, Input, Context> From<(&'a P, &'a mut R, &'a Op, &'a mut Input, &'a mut Context)>
    for RestrictionReader<'a, R, P, Op, Input, Context>
{
    fn from(
        (classifier, runner, operators, inputs, resources): (
            &'a P,
            &'a mut R,
            &'a Op,
            &'a mut Input,
            &'a mut Context,
        ),
    ) -> Self {
        Self::with(classifier, runner, operators, inputs, resources)
    }
}

impl<R, P, Op, S, Input, Context> RestrictionServicePort<S>
    for RestrictionReader<'_, R, P, Op, Input, Context>
where
    S: Tables,
    R: Run<S>,
    P: CompletenessServicePort,
    Op: OperatorCatalog,
    Input: PlanInputs<S>,
    Context: Resources,
{
    /// Restrict absence-sensitive steps before the worker evaluates the root.
    ///
    /// # Errors
    /// Propagate the runner's error for a failed restricted step.
    fn restrict_uncertain(
        mut self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        incomplete: &[IncompleteRead],
    ) -> Result<(), OperatorFault> {
        if incomplete.is_empty() {
            return Ok(());
        }
        let mut direct: FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> = FxHashMap::default();
        for item in incomplete {
            let _inserted = direct.entry(item.input).or_default().insert(item.scope);
        }
        let order = topological_demanded(plan, root);
        let mut affected: FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> = FxHashMap::default();
        let after_last_file = matches!(self.inputs.phase(), RunPhase::AfterLastFile(_));

        for node in order {
            let mut here = BTreeSet::new();
            if let Some(scopes) = direct.get(&node) {
                here.extend(scopes.iter().copied());
            }
            let node_inputs = PreparedNode::from((plan, node)).inputs;
            for &src in node_inputs {
                if let Some(src_scopes) = affected.get(&src) {
                    here.extend(src_scopes.iter().copied());
                }
            }
            let name = self.operators.name(PreparedNode::from((plan, node)).call);
            match self.classifier.sensitivity_of(name) {
                AbsenceSensitivity::Monotonic => {}
                AbsenceSensitivity::OrderedRight(src_idx) => {
                    let src_scopes = match PreparedNode::from((plan, node))
                        .sources
                        .get(usize::from(src_idx))
                    {
                        Some(BoundSource::Node(src)) => affected.get(src),
                        Some(_) => direct.get(&node),
                        None => node_inputs
                            .get(usize::from(src_idx))
                            .and_then(|src| affected.get(src)),
                    };
                    if let Some(src_scopes) = src_scopes
                        && !src_scopes.is_empty()
                    {
                        let shape = PreparedNode::from((plan, node)).shape;
                        if !after_last_file || src_scopes.contains(&IncompleteScope::Repository) {
                            self.seed_empty_node::<S>(shape, node);
                        } else {
                            let excluded =
                                Vec::from_iter(src_scopes.iter().filter_map(|scope| match scope {
                                    IncompleteScope::File(file_id) => {
                                        Some(CellWord::from(u64::from(u32::from(*file_id))))
                                    }
                                    IncompleteScope::Repository => None,
                                }));
                            ryo_operators::file_run::factory::new(
                                &mut *self.runner,
                                &mut *self.inputs,
                                &mut *self.resources,
                            )
                            .as_of_excluding(plan, node, &excluded)?;
                            match self.runner.table(node) {
                                NodeTable::Materialized(table) => {
                                    self.runner.seed(node, table);
                                }
                                NodeTable::Absent | NodeTable::Empty => {
                                    self.seed_empty_node::<S>(shape, node);
                                }
                            }
                        }
                    }
                }
                AbsenceSensitivity::WithholdInput(src_idx) => {
                    let src_scopes = match PreparedNode::from((plan, node))
                        .sources
                        .get(usize::from(src_idx))
                    {
                        Some(BoundSource::Node(src)) => affected.get(src),
                        Some(_) => direct.get(&node),
                        None => node_inputs
                            .get(usize::from(src_idx))
                            .and_then(|src| affected.get(src)),
                    };
                    if let Some(src_scopes) = src_scopes
                        && !src_scopes.is_empty()
                    {
                        let shape = PreparedNode::from((plan, node)).shape;
                        if !after_last_file || src_scopes.contains(&IncompleteScope::Repository) {
                            self.seed_empty_node::<S>(shape, node);
                        } else {
                            ryo_operators::file_run::factory::new(
                                &mut *self.runner,
                                &mut *self.inputs,
                                &mut *self.resources,
                            )
                            .run(plan, node)?;
                            self.filter_uncertain_output::<S>(node, shape, src_scopes);
                        }
                    }
                }
            }
            let _old = affected.insert(node, here);
        }
        Ok(())
    }
}

/// Collects every plan node reachable from `root` in topological (input-before-consumer) order.
fn topological_demanded(plan: &PreparedProgram, root: PlanNodeId) -> Vec<PlanNodeId> {
    let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
    let mut order = Vec::new();
    let mut stack = vec![(root, false)];
    while let Some((node, expanded)) = stack.pop() {
        if expanded {
            order.push(node);
            continue;
        }
        if !visited.insert(node) {
            continue;
        }
        stack.push((node, true));
        for &src in PreparedNode::from((plan, node)).inputs {
            if !visited.contains(&src) {
                stack.push((src, false));
            }
        }
    }
    order
}

impl<R, P, Op, Input, Context> RestrictionReader<'_, R, P, Op, Input, Context> {
    /// Constructs an empty table matching `shape` in `buffers` and seeds it at `node`.
    fn seed_empty_node<S>(&mut self, shape: &Shape, node: PlanNodeId)
    where
        S: Tables,
        R: Run<S>,
    {
        let runner = &mut *self.runner;
        let prepared = runner.writes().prepare(shape);
        let writer = runner.writes().write(&prepared, RowCount::from(0_usize));
        let empty = writer.finish();
        runner.seed(node, empty);
    }

    /// Filters a materialized output table to rows whose file/node key is outside `affected_files`.
    fn filter_uncertain_output<S>(
        &mut self,
        node: PlanNodeId,
        shape: &Shape,
        affected_files: &BTreeSet<IncompleteScope>,
    ) where
        S: Tables,
        R: Run<S>,
    {
        let runner = &mut *self.runner;
        let handle = match runner.table(node) {
            NodeTable::Absent | NodeTable::Empty => {
                self.seed_empty_node::<S>(shape, node);
                return;
            }
            NodeTable::Materialized(table) => table,
        };
        let columns = Shape::as_ref(shape);
        let file_col = columns
            .iter()
            .enumerate()
            .find(|(_, col)| matches!(col.kind, CellKind::File | CellKind::Node))
            .map(|(idx, col)| {
                (
                    ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    col.kind,
                )
            });
        let Some((key_col, key_kind)) = file_col else {
            self.seed_empty_node::<S>(shape, node);
            return;
        };
        let kept_rows = {
            let reader = runner.as_ref().read(&handle);
            let row_count = usize::from(reader.rows());
            let key_cursor = reader.column(key_col);
            let mut kept = Vec::with_capacity(row_count);
            for row_idx in 0_usize..row_count {
                let row_num = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                let raw = u64::from(key_cursor.at(row_num));
                if raw == NULL_WORD {
                    continue;
                }
                let file_id = match key_kind {
                    CellKind::Node => u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX),
                    CellKind::File => u32::try_from(raw).unwrap_or(u32::MAX),
                    CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => {
                        continue;
                    }
                };
                if !affected_files.contains(&IncompleteScope::File(FileId::from(file_id))) {
                    kept.push(row_num);
                }
            }
            kept
        };
        let all_cols: Vec<ColumnNumber> = (0_usize..columns.len())
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let prepared = runner.writes().prepare(shape);
        let mut writer = runner
            .writes()
            .write(&prepared, RowCount::from(kept_rows.len()));
        {
            let reader = runner.as_ref().read(&handle);
            writer.gather(
                all_cols
                    .iter()
                    .map(|&col| kept_rows.iter().map(move |&row| reader.cell(row, col))),
                RowCount::from(kept_rows.len()),
            );
        }
        let filtered = writer.finish();
        runner.seed(node, filtered);
    }
}

/// Computes the set of plan nodes proved empty from independently complete empty bases.
#[cfg(test)]
fn prove_empty_nodes(
    plan: &PreparedProgram,
    root: PlanNodeId,
    mut is_complete_empty: impl FnMut(PlanNodeId) -> EmptinessProof,
) -> FxHashSet<PlanNodeId> {
    let order = topological_demanded(plan, root);
    let mut empty: FxHashSet<PlanNodeId> = FxHashSet::default();
    for node in order {
        if is_complete_empty(node) == EmptinessProof::ProvedEmpty {
            let _inserted = empty.insert(node);
            continue;
        }
        let node_inputs = PreparedNode::from((plan, node)).inputs;
        if node_inputs.is_empty() {
            continue;
        }
        let proved = match PreparedNode::from((plan, node)).summary.gate {
            Gate::Always => false,
            Gate::AllOf(req) => {
                !req.0.is_empty()
                    && req.0.iter().any(|&input_idx| {
                        node_inputs
                            .get(usize::from(input_idx))
                            .is_some_and(|src| empty.contains(src))
                    })
            }
            Gate::AnyOf(branches) => {
                !branches.0.is_empty()
                    && branches.0.iter().all(|&input_idx| {
                        node_inputs
                            .get(usize::from(input_idx))
                            .is_some_and(|src| empty.contains(src))
                    })
            }
        };
        if proved {
            let _inserted = empty.insert(node);
        }
    }
    empty
}

/// Reports whether `root` is proved empty by independently complete empty inputs.
#[cfg(test)]
#[must_use = "Use covered_empty to clear immaterial partial reads on an empty rule."]
pub(crate) fn covered_empty(
    plan: &PreparedProgram,
    root: PlanNodeId,
    is_complete_empty: impl FnMut(PlanNodeId) -> EmptinessProof,
) -> EmptinessProof {
    if prove_empty_nodes(plan, root, is_complete_empty).contains(&root) {
        EmptinessProof::ProvedEmpty
    } else {
        EmptinessProof::NotProved
    }
}

/// Returns the plan nodes reachable from `root` without traversing proved-empty local nodes.
#[cfg(test)]
#[must_use = "Filter partial reads to inputs remaining in the returned reachable set."]
pub(crate) fn reachable_partials(
    plan: &PreparedProgram,
    root: PlanNodeId,
    is_complete_empty: impl FnMut(PlanNodeId) -> EmptinessProof,
) -> FxHashSet<PlanNodeId> {
    let empty = prove_empty_nodes(plan, root, is_complete_empty);
    let mut reached: FxHashSet<PlanNodeId> = FxHashSet::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if empty.contains(&node) || !reached.insert(node) {
            continue;
        }
        for &src in PreparedNode::from((plan, node)).inputs {
            stack.push(src);
        }
    }
    reached
}
