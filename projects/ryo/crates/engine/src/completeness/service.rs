//! Propagates uncertainty from incomplete inputs, withholds uncertain negative/group outputs,
//! excludes affected right partitions before `as-of` ranking, and detects covered-empty emits.
use super::constants::POINT_SENSITIVITY;
use super::interface::{CompletenessServicePort, RestrictionServicePort, SessionServicePort};
#[cfg(test)]
use super::service_test::Selected;
use super::types::NamedPartial;
use super::types::{CompletenessPoint, IncompleteRead, IncompleteScope};
use crate::scan::constants::NULL_WORD;
use crate::scan::types::PartialRead;
use crate::scan::types::ScanPoint;
use instrumentation::{Instruments, PointName};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::completeness::interface::CompletenessServicePort as Classifier;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::file_run::interface::FileSessionServicePort;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
use ryo_table::table::types::Half;
use ryo_table::table::types::TableOrdinal;

use core::marker::PhantomData;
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

use super::types::RulePartials;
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

/// Worker absence-classification and restriction service.
#[derive(Clone, Debug)]
pub(super) struct CompletenessService<I> {
    /// Worker instrumentation recorder.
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
        = RestrictionWriter<'a, Self, S, R, Op, Input, Context>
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
        named: impl Iterator<Item = NamedPartial<'a>>,
    ) -> RulePartials {
        let start = self.instruments.enter(ScanPoint::RuleCoverage.into());
        let mut partials = layout_partials.to_vec();
        let mut named = named.peekable();
        if named.peek().is_some() {
            let selected = BoundReadsView::from((bound, binding_num)).0;
            for NamedPartial { relation, partial } in named {
                if match selected {
                    Ok(reads) => reads.declared.contains(relation),
                    Err(_) => true,
                } {
                    partials.push(partial.clone());
                }
            }
        }
        self.instruments.leave(start, &[]);
        RulePartials(partials)
    }
}

/// Exclusive worker writer frame used during a single restricted evaluation.
pub(super) struct RestrictionWriter<'a, P, S, R, Op, Input, Context> {
    /// Borrowed operator absence classifier.
    classifier: &'a P,
    /// Operator runner supplying table reads, writes, and restricted node seeds.
    runner: &'a mut R,
    /// Catalog resolving each operator call to its logical name.
    operators: &'a Op,
    /// Per-file or cross-file operator inputs.
    inputs: &'a mut Input,
    /// Render and dictionary resources for the active worker.
    resources: &'a mut Context,
    /// Store family marker binding `S` to the restriction session.
    store: PhantomData<fn() -> S>,
}

impl<'a, P, S, R, Op, Input, Context> RestrictionWriter<'a, P, S, R, Op, Input, Context> {
    /// Binds classifier, runner, catalog, inputs, and resources for one restricted evaluation.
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
            store: PhantomData,
        }
    }
}

impl<'a, P, S, R, Op, Input, Context>
    From<(&'a P, &'a mut R, &'a Op, &'a mut Input, &'a mut Context)>
    for RestrictionWriter<'a, P, S, R, Op, Input, Context>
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

/// Primary file-key column in a table schema.
#[derive(Clone, Copy)]
struct FileKeyColumn {
    /// Physical column index.
    col: ColumnNumber,
    /// Whether the column holds `File` or `Node` cells.
    kind: CellKind,
}

/// Identifies the primary file-key column in `shape` (`File` or `Node`), if any.
fn file_key_column(shape: &Shape) -> Option<FileKeyColumn> {
    let (idx, col) = Shape::as_ref(shape)
        .iter()
        .enumerate()
        .find(|(_, col)| matches!(col.kind, CellKind::File | CellKind::Node))?;
    Some(FileKeyColumn {
        col: ColumnNumber::from(TableOrdinal::from_index(idx).0),
        kind: col.kind,
    })
}

/// Extracts the [`FileId`] encoded by a non-null `File` or `Node` cell word.
fn cell_file_id(kind: CellKind, word: CellWord) -> Option<FileId> {
    let raw = u64::from(word);
    if raw == NULL_WORD {
        return None;
    }
    let raw_id = match kind {
        CellKind::Node => u32::from(Half::high(word)),
        CellKind::File => match u32::try_from(raw) {
            Ok(id) => id,
            Err(_) => return None,
        },
        CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => return None,
    };
    Some(FileId::from(raw_id))
}

/// Resolves the set of upstream incomplete scopes affecting input slot `src_idx` of `node`.
fn source_scopes<'a>(
    plan: &PreparedProgram,
    node: PlanNodeId,
    src_idx: Count,
    node_inputs: &[PlanNodeId],
    direct: &'a FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>>,
    affected: &'a FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>>,
) -> Option<&'a BTreeSet<IncompleteScope>> {
    match PreparedNode::from((plan, node))
        .sources
        .get(usize::from(src_idx))
    {
        Some(BoundSource::Node(src)) => affected.get(src),
        Some(_) => direct.get(&node),
        None => {
            let src = node_inputs.get(usize::from(src_idx))?;
            affected.get(src)
        }
    }
}

/// Groups direct incomplete scopes by their originating plan node.
fn collect_direct_scopes(
    incomplete: &[IncompleteRead],
) -> FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> {
    let mut direct: FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> = FxHashMap::default();
    for item in incomplete {
        let _inserted = direct.entry(item.input).or_default().insert(item.scope);
    }
    direct
}

/// Yields excluded file-ID cell words for every per-file incomplete scope.
fn excluded_file_words(scopes: &BTreeSet<IncompleteScope>) -> impl Iterator<Item = CellWord> + '_ {
    scopes.iter().filter_map(|scope| match scope {
        IncompleteScope::File(file_id) => Some(CellWord::from(u64::from(u32::from(*file_id)))),
        IncompleteScope::Repository => None,
    })
}

/// Returns every column ordinal `[0..len)` in `shape`.
fn all_shape_columns(shape: &Shape) -> Vec<ColumnNumber> {
    (0_usize..Shape::as_ref(shape).len())
        .map(|idx| ColumnNumber::from(TableOrdinal::from_index(idx).0))
        .collect()
}

impl<P, S, R, Op, Input, Context> RestrictionWriter<'_, P, S, R, Op, Input, Context>
where
    S: Tables,
    R: Run<S>,
{
    /// Collects row numbers whose file key in `key` is not present in `scopes`.
    fn collect_kept_rows(
        &self,
        table: &S::Table,
        key: FileKeyColumn,
        scopes: &BTreeSet<IncompleteScope>,
    ) -> Vec<RowNumber> {
        let reader = self.runner.as_ref().read(table);
        let row_count = usize::from(reader.rows());
        let key_cursor = reader.column(key.col);
        let mut kept = Vec::with_capacity(row_count);
        for row_idx in 0_usize..row_count {
            let row_num = RowNumber::from(TableOrdinal::from_index(row_idx).0);
            if let Some(fid) = cell_file_id(key.kind, key_cursor.at(row_num))
                && !scopes.contains(&IncompleteScope::File(fid))
            {
                kept.push(row_num);
            }
        }
        kept
    }
}

/// Expands the restriction pass body for both production and test classifiers.
macro_rules! restrict_uncertain_impl {
    ($self:expr, $plan:expr, $root:expr, $incomplete:expr) => {{
        let this = $self;
        let plan = $plan;
        let root = $root;
        let incomplete = $incomplete;
        if incomplete.is_empty() {
            return Ok(());
        }
        let seed_empty = |runner: &mut R, shape: &Shape, node: PlanNodeId| {
            let prepared = runner.writes().prepare(shape);
            let empty = runner
                .writes()
                .write(&prepared, RowCount::from(0_usize))
                .finish();
            runner.seed(node, empty);
        };
        let direct = collect_direct_scopes(incomplete);
        let mut affected: FxHashMap<PlanNodeId, BTreeSet<IncompleteScope>> = FxHashMap::default();
        let after_last_file = matches!(this.inputs.phase(), RunPhase::AfterLastFile(_));

        for node in topological_demanded(plan, root) {
            let mut here = direct.get(&node).cloned().unwrap_or_default();
            let node_inputs = PreparedNode::from((plan, node)).inputs;
            for &src in node_inputs {
                if let Some(src_scopes) = affected.get(&src) {
                    here.extend(src_scopes.iter().copied());
                }
            }
            let name = this.operators.name(PreparedNode::from((plan, node)).call);
            match this.classifier.sensitivity_of(name) {
                AbsenceSensitivity::Monotonic => {}
                AbsenceSensitivity::OrderedRight(src_idx) => {
                    if let Some(scopes) =
                        source_scopes(plan, node, src_idx, node_inputs, &direct, &affected)
                        && !scopes.is_empty()
                    {
                        let shape = PreparedNode::from((plan, node)).shape;
                        if !after_last_file || scopes.contains(&IncompleteScope::Repository) {
                            seed_empty(this.runner, shape, node);
                        } else {
                            let excluded: Vec<_> = excluded_file_words(scopes).collect();
                            this.runner.file()(this.inputs, this.resources)
                                .as_of_excluding(plan, node, &excluded)?;
                            match this.runner.table(node) {
                                NodeTable::Materialized(table) => {
                                    this.runner.seed(node, table);
                                }
                                NodeTable::Absent | NodeTable::Empty => {
                                    seed_empty(this.runner, shape, node);
                                }
                            }
                        }
                    }
                }
                AbsenceSensitivity::WithholdInput(src_idx) => {
                    if let Some(scopes) =
                        source_scopes(plan, node, src_idx, node_inputs, &direct, &affected)
                        && !scopes.is_empty()
                    {
                        let shape = PreparedNode::from((plan, node)).shape;
                        if !after_last_file || scopes.contains(&IncompleteScope::Repository) {
                            seed_empty(this.runner, shape, node);
                        } else {
                            this.runner.file()(this.inputs, this.resources).run(plan, node)?;
                            let filter_spec = match this.runner.table(node) {
                                NodeTable::Materialized(table) => {
                                    file_key_column(shape).map(|col| (table, col))
                                }
                                NodeTable::Absent | NodeTable::Empty => None,
                            };
                            let Some((handle, key)) = filter_spec else {
                                seed_empty(this.runner, shape, node);
                                let _old = affected.insert(node, here);
                                continue;
                            };
                            let kept_rows = this.collect_kept_rows(&handle, key, scopes);
                            let all_cols = all_shape_columns(shape);
                            let kept_count = RowCount::from(kept_rows.len());
                            let prepared = this.runner.writes().prepare(shape);
                            let mut writer = this.runner.writes().write(&prepared, kept_count);
                            let table_reader = this.runner.as_ref().read(&handle);
                            writer.gather(
                                all_cols.iter().map(|&col| {
                                    kept_rows
                                        .iter()
                                        .map(move |&row| table_reader.cell(row, col))
                                }),
                                kept_count,
                            );
                            let filtered = writer.finish();
                            this.runner.seed(node, filtered);
                        }
                    }
                }
            }
            let _old = affected.insert(node, here);
        }
        Ok(())
    }};
}

impl<I, S, R, Op, Input, Context> RestrictionServicePort<S>
    for RestrictionWriter<'_, CompletenessService<I>, S, R, Op, Input, Context>
where
    I: Instruments,
    S: Tables,
    R: Run<S>,
    Op: OperatorCatalog,
    Input: PlanInputs<S>,
    Context: Resources,
{
    /// Restrict absence-sensitive steps before the worker evaluates the root.
    ///
    /// # Errors
    /// Propagate the runner's error for a failed restricted step.
    fn restrict_uncertain(
        &mut self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        incomplete: &[IncompleteRead],
    ) -> Result<(), OperatorFault> {
        restrict_uncertain_impl!(self, plan, root, incomplete)
    }
}

#[cfg(test)]
impl<P, S, R, Op, Input, Context> RestrictionServicePort<S>
    for RestrictionWriter<'_, Selected<P>, S, R, Op, Input, Context>
where
    P: Classifier,
    S: Tables,
    R: Run<S>,
    Op: OperatorCatalog,
    Input: PlanInputs<S>,
    Context: Resources,
{
    fn restrict_uncertain(
        &mut self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        incomplete: &[IncompleteRead],
    ) -> Result<(), OperatorFault> {
        restrict_uncertain_impl!(self, plan, root, incomplete)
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
        let proved = match &PreparedNode::from((plan, node)).summary.gate {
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

impl From<CompletenessPoint> for PointName {
    fn from(point: CompletenessPoint) -> Self {
        match point {
            CompletenessPoint::Sensitivity => {
                const { instrumentation::point_literal(POINT_SENSITIVITY) }
            }
        }
    }
}

impl<I: Instruments, S: Tables, R: Run<S>, Op, Input: PlanInputs<S>, Context: Resources>
    SessionServicePort<S>
    for RestrictionWriter<'_, CompletenessService<I>, S, R, Op, Input, Context>
{
    fn session<'a>(&'a mut self) -> impl FileSessionServicePort<Table = S::Table> + 'a
    where
        S: 'a,
    {
        self.runner.file()(self.inputs, self.resources)
    }
}

#[cfg(test)]
impl<P, S: Tables, R: Run<S>, Op, Input: PlanInputs<S>, Context: Resources> SessionServicePort<S>
    for RestrictionWriter<'_, Selected<P>, S, R, Op, Input, Context>
{
    fn session<'a>(&'a mut self) -> impl FileSessionServicePort<Table = S::Table> + 'a
    where
        S: 'a,
    {
        self.runner.file()(self.inputs, self.resources)
    }
}
