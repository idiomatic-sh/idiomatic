//! Propagates uncertainty from incomplete inputs, withholds uncertain negative/group outputs,
//! excludes affected right partitions before `as-of` ranking, and detects covered-empty emits.

use super::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::file_visit::types::GroupKey;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::concepts::rule_dispatch::types::{GroupLayoutKey, RuleLoopContext};
use crate::scan::constants::NULL_WORD;
use crate::scan::types::BindingLayout;
use rustc_hash::{FxHashMap, FxHashSet};
#[cfg(test)]
use ryo_operators::Gate;
use ryo_operators::{
    FileBuffers, NodeTable, OperatorCatalog, OperatorFault, OperatorName, PlanInputs, PlanNodeId,
    PreparedProgram, Resources, Run, RunPhase,
};
use ryo_relations::cells::types::FileId;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, Count, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use std::collections::BTreeSet;

/// Whether a plan node is proved empty from independently complete empty bases.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmptinessProof {
    /// Proved empty solely from complete empty inputs.
    ProvedEmpty,
    /// Not proved empty from complete empty inputs.
    NotProved,
}

/// Identifies which upstream input ordinal is absence-sensitive for negative or grouping steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AbsenceSensitivity {
    /// No absence sensitivity (monotonic step).
    Monotonic,
    /// Ordered nearest-match step whose right input must exclude affected files.
    OrderedRight(Count),
    /// Negative or grouping step whose output must withhold rows from affected files.
    WithholdInput(Count),
}

/// Constructed completeness service owning its operator runner and operator catalog.
#[derive(Clone, Debug)]
pub struct CompletenessService<R, Op> {
    /// Operator graph runner used to execute restricted uncertain steps.
    runner: R,
    /// Operator catalog resolving operator names for absence sensitivity.
    operators: Op,
}

impl<R, Op> CompletenessService<R, Op> {
    /// Constructs a [`CompletenessService`] from its injected `runner` and `operators`.
    #[must_use = "Constructing CompletenessService has no effect unless restrict_uncertain is called."]
    pub const fn new(runner: R, operators: Op) -> Self {
        Self { runner, operators }
    }

    /// Borrows the owned operator runner.
    #[must_use = "Use the borrowed runner to execute operator graphs."]
    pub(crate) const fn runner(&self) -> &R {
        &self.runner
    }

    /// Borrows the owned operator catalog.
    #[must_use = "Use the borrowed operator catalog to resolve operator names."]
    pub(crate) const fn operators(&self) -> &Op {
        &self.operators
    }
}

impl<R, Op> CompletenessService<R, Op>
where
    Op: OperatorCatalog,
{
    /// Classifies an operator's absence sensitivity from its catalog [`OperatorName`].
    fn sensitivity_of(&self, plan: &PreparedProgram, node: PlanNodeId) -> AbsenceSensitivity {
        let call = ryo_operators::prepare::service::call(plan, node);
        match self.operators.name(call) {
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
        }
    }

    /// Propagates repository and per-file uncertainty from `incomplete` inputs through `plan` up to
    /// `root`, withholding uncertain negative/group rows and excluding affected right partitions
    /// before `as-of` ranking.
    ///
    /// # Errors
    ///
    /// Propagates any [`OperatorFault`] raised while evaluating an affected cross-file step.
    pub fn restrict_uncertain<S>(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        incomplete: &[IncompleteRead],
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Run<S>,
    {
        if incomplete.is_empty() {
            return Ok(());
        }
        let mut direct: FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> = FxHashMap::default();
        for item in incomplete {
            let _inserted = direct.entry(item.input).or_default().insert(item.scope);
        }
        let order = topological_demanded(plan, root);
        let mut affected: FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> = FxHashMap::default();
        let after_last_file = matches!(inputs.phase(), RunPhase::AfterLastFile(_));

        for node in order {
            let mut here = BTreeSet::new();
            if let Some(scopes) = direct.get(&node) {
                here.extend(scopes.iter().copied());
            }
            let node_inputs = ryo_operators::prepare::service::inputs(plan, node);
            for &src in node_inputs {
                if let Some(src_scopes) = affected.get(&src) {
                    here.extend(src_scopes.iter().copied());
                }
            }
            match self.sensitivity_of(plan, node) {
                AbsenceSensitivity::Monotonic => {}
                AbsenceSensitivity::OrderedRight(src_idx) => {
                    let src_scopes = match ryo_operators::prepare::service::sources(plan, node)
                        .get(usize::from(src_idx))
                    {
                        Some(ryo_operators::BoundSource::Node(src)) => affected.get(src),
                        Some(_) => direct.get(&node),
                        None => node_inputs
                            .get(usize::from(src_idx))
                            .and_then(|src| affected.get(src)),
                    };
                    if let Some(src_scopes) = src_scopes
                        && !src_scopes.is_empty()
                    {
                        let shape = ryo_operators::prepare::service::shape(plan, node);
                        if !after_last_file || src_scopes.contains(&IncompleteScope::Repository) {
                            seed_empty_node(buffers, shape, node);
                        } else {
                            let excluded =
                                Vec::from_iter(src_scopes.iter().filter_map(|scope| match scope {
                                    IncompleteScope::File(file_id) => {
                                        Some(CellWord::from(u64::from(u32::from(*file_id))))
                                    }
                                    IncompleteScope::Repository => None,
                                }));
                            self.runner.as_of_excluding(
                                plan, node, &excluded, buffers, inputs, resources,
                            )?;
                            match ryo_operators::run::service::table(buffers, node) {
                                NodeTable::Materialized(table) => {
                                    ryo_operators::run::service::seed(buffers, node, table);
                                }
                                NodeTable::Absent | NodeTable::Empty => {
                                    seed_empty_node(buffers, shape, node);
                                }
                            }
                        }
                    }
                }
                AbsenceSensitivity::WithholdInput(src_idx) => {
                    let src_scopes = match ryo_operators::prepare::service::sources(plan, node)
                        .get(usize::from(src_idx))
                    {
                        Some(ryo_operators::BoundSource::Node(src)) => affected.get(src),
                        Some(_) => direct.get(&node),
                        None => node_inputs
                            .get(usize::from(src_idx))
                            .and_then(|src| affected.get(src)),
                    };
                    if let Some(src_scopes) = src_scopes
                        && !src_scopes.is_empty()
                    {
                        let shape = ryo_operators::prepare::service::shape(plan, node);
                        if !after_last_file || src_scopes.contains(&IncompleteScope::Repository) {
                            seed_empty_node(buffers, shape, node);
                        } else {
                            self.runner.run(plan, node, buffers, inputs, resources)?;
                            filter_uncertain_output(buffers, node, shape, src_scopes);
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
        for &src in ryo_operators::prepare::service::inputs(plan, node) {
            if !visited.contains(&src) {
                stack.push((src, false));
            }
        }
    }
    order
}

/// Constructs an empty table matching `shape` in `buffers` and seeds it at `node`.
fn seed_empty_node<S>(buffers: &mut FileBuffers<S>, shape: &Shape, node: PlanNodeId)
where
    S: Tables,
{
    let prepared = ryo_operators::run::service::prepare(buffers, shape);
    let writer = ryo_operators::run::service::write(buffers, &prepared, RowCount::from(0_usize));
    let empty = writer.finish();
    ryo_operators::run::service::seed(buffers, node, empty);
}

/// Filters a materialized output table to rows whose file/node key is outside `affected_files`.
fn filter_uncertain_output<S>(
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    shape: &Shape,
    affected_files: &BTreeSet<IncompleteScope>,
) where
    S: Tables,
{
    let handle = match ryo_operators::run::service::table(buffers, node) {
        NodeTable::Absent | NodeTable::Empty => {
            seed_empty_node(buffers, shape, node);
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
        seed_empty_node(buffers, shape, node);
        return;
    };
    let kept_rows = {
        let reader = ryo_operators::run::service::read(buffers, &handle);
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
                CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => continue,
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
    let prepared = ryo_operators::run::service::prepare(buffers, shape);
    let mut writer =
        ryo_operators::run::service::write(buffers, &prepared, RowCount::from(kept_rows.len()));
    {
        let reader = ryo_operators::run::service::read(buffers, &handle);
        writer.gather(
            all_cols
                .iter()
                .map(|&col| kept_rows.iter().map(move |&row| reader.cell(row, col))),
            RowCount::from(kept_rows.len()),
        );
    }
    let filtered = writer.finish();
    ryo_operators::run::service::seed(buffers, node, filtered);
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
        let node_inputs = ryo_operators::prepare::service::inputs(plan, node);
        if node_inputs.is_empty() {
            continue;
        }
        let proved = match ryo_operators::prepare::service::gate(plan, node) {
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
        for &src in ryo_operators::prepare::service::inputs(plan, node) {
            stack.push(src);
        }
    }
    reached
}

/// Determines the completeness of each binding's inputs before evaluation.
#[derive(Debug)]
pub(crate) struct CoverageService<I> {
    /// Recorder bound by rule dispatch.
    instruments: I,
}

impl<I: instrumentation::Instruments> CoverageService<I> {
    /// Bind the recorder once for all files.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Collects project-layout and declared named partial reads relevant to one enabled binding.
    ///
    /// Catalog relation partials from `FileFactCache` are NOT pre-attached here; they are attributed
    /// dynamically per binding in `RuleEvalService` only for catalog relations that this binding
    /// actually demands during evaluation, so enabling an unrelated rule cannot alter outcomes.
    pub(crate) fn collect_rule_partials<S, P, O>(
        &self,
        key: GroupKey,
        layout: BindingLayout,
        group: &crate::scan::concepts::file_visit::types::PreparedGroup,
        binding_num: ryo_plan::lower::types::BindingNumber,
        loop_ctx: &RuleLoopContext<'_, S, P, O>,
    ) -> Vec<PartialRead>
    where
        S: Tables,
    {
        let start = self
            .instruments
            .enter(crate::scan::types::ScanPoint::RuleCoverage.into());
        let mut partials = Vec::new();
        if let BindingLayout::Selected(layout_idx) = layout
            && let Some(extra) = loop_ctx.populated.partials.get(&GroupLayoutKey {
                group: key,
                layout: layout_idx,
            })
        {
            partials.extend(extra.iter().cloned());
        }
        if let Some(named_res) = loop_ctx.group_named.get(&key)
            && !named_res.partials.is_empty()
        {
            if let Ok(reads) = ryo_programs::reads(&group.bound, binding_num) {
                for entry in &named_res.partials {
                    if reads.declared.contains(&entry.relation) {
                        partials.push(entry.value.clone());
                    }
                }
            } else {
                partials.extend(named_res.partials.iter().map(|entry| entry.value.clone()));
            }
        }
        self.instruments.leave(start, &[]);
        partials
    }
}
