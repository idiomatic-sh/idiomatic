// ignore: idiomatic.arch/file-length - KernelsService owns all inherent &self methods using its injected compare and instruments collaborators in one module (clippy::multiple_inherent_impl forbids splitting inherent impls across files)
//! Invoke the selected operator implementation over bound schemas and worker tables.
use crate::compare::collections::functions::interface::{
    FunctionOperation, KernelBinding, PredicateMode, ScalarBindings, ScalarFamily, ScalarSelection,
};
use crate::compare::concepts::binding::interface::ScalarWords;
use crate::compare::interface::Compare;
use crate::compare::schema::ScalarCell;
use crate::compare::service::ScalarFunctions;
use crate::compare::service::{
    compare, compare_cells, matched, read_row_cell, spelling, spelling_id, test_scalar, verdict,
};
use crate::compare::types::{
    BoundComparison, Function, LiteralText, Membership, PredicateOutcome, Scalar,
};
use crate::kernels::concepts::band::interface::PairKernel as _;
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::concepts::execute::interface::StandardKernels as _;
use crate::kernels::concepts::execute::schema::{
    AntiPhase, KernelDispatch, KernelProgress, KernelState, PairProbeState, PrimaryCount, PullKind,
};
use crate::kernels::concepts::execute::service::{self as execute, check_step_ready};
use crate::kernels::concepts::flat_eval::interface::ProjectionBinding as _;
use crate::kernels::concepts::keyed::interface::KeyedKernels as _;
use crate::kernels::concepts::keyed::schema::{
    Form, NullKeyPolicy, PairProbePhase, PendingPairFrame, ProbeTarget, RestrictedTarget,
    SelectProbe,
};
use crate::kernels::concepts::keyed::service as keyed;
use crate::kernels::concepts::ordered_sets::interface::SetKernels as _;
use crate::kernels::concepts::recipe::types::{BoundOperation, PreparedStep, StepRecipe};
use crate::kernels::concepts::select::service as select_kernel;
use crate::kernels::concepts::select_order::interface::PairedOrder as _;
use crate::kernels::concepts::select_order::service as select_order;
use crate::kernels::concepts::unary::interface::UnaryKernels as _;
use crate::kernels::interface::Kernels;
use crate::kernels::types::{Evaluation, KernelRun, Replacements, Swapped};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::interface::{
    BaseKernel as _, SelectKernel as _,
};
use crate::operator_catalog::collections::operators::select::types::{SelectArguments, Selection};
use crate::operator_catalog::concepts::arguments::types::ProbeMark;
use crate::operator_catalog::concepts::columns::interface::RowWrite as _;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::predicate_facts::interface::PredicateFacts as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns;
use crate::operator_catalog::concepts::select_execution::interface::CandidateRows as _;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecution;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::BoundNode;
use crate::run::concepts::evaluate::interface::OutputInstallation as _;
use crate::run::concepts::evaluate::service::{bound_node, cached_recipe, store_recipe};
use crate::run::concepts::inputs::interface::InputResolution as _;
use crate::run::concepts::inputs::service::{
    count_input, fill_and_read_fact, open_node_input, read_filled_fact,
};
use crate::run::concepts::native_keyed::interface::BucketSelection as _;
use crate::run::concepts::native_keyed::schema::BucketedScan;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::interface::LazyOutput as _;
use crate::run::concepts::writers::schema::LazyWriter;
use crate::run::concepts::writers::service::{finish_lazy_table, lazy_writer_from, open_lazy};
use crate::run::interface::{PlanInputs, Run as _};
use crate::run::interface::{Publication, WorkerMemo, WorkerResults as _};
use crate::run::schema::ResolvedInput;
use crate::run::service::RunService;
use crate::run::types::NodeTable;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use operators::interface::{OperatorBindings, OperatorRecipe};
use ryo_table::{ColumnRead, RowHit, RowNumber, StoredRead as _, TableRead, Tables};
use std::cell::OnceCell;

/// Concrete kernel set shared by all nodes of one graph.
#[derive(Clone, Debug)]
pub struct KernelsService<
    C,
    I,
    Sel,
    Ops = crate::operator_catalog::service::OperatorItems,
    Fns = crate::compare::service::FunctionItems,
> {
    /// Scalar evaluation supplied by the composition root.
    compare: C,
    /// Planner and scanner supplied for this worker.
    select: Sel,
    /// Operator recipes selected with the worker.
    operators: Ops,
    /// Scalar operations bound to the worker's selected instrumentation.
    functions: ScalarFunctions<I, Fns>,
}
impl<C, I, Sel, Ops: OperatorBindings<OperatorCall>, Fns>
    operators::interface::OperatorShape<OperatorCall> for KernelsService<C, I, Sel, Ops, Fns>
{
    fn shape_of(
        &self,
        call: &OperatorCall,
        inputs: &[&ryo_table::Shape],
    ) -> Result<ryo_table::Shape, OperatorFault> {
        self.operators.shape_of(call, inputs)
    }
}

impl<C, I, Sel, Ops: OperatorBindings<OperatorCall>, Fns> OperatorRecipe<OperatorCall>
    for KernelsService<C, I, Sel, Ops, Fns>
{
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&ryo_table::Shape],
        symbols: &mut impl ryo_symbols::Intern,
    ) -> Result<PreparedStep, OperatorFault> {
        self.operators.bind_item(call, inputs, symbols)
    }
}
impl<C, I: Instruments, Sel, Ops, Fns: ScalarSelection<ScalarFunctions<I, Fns>>>
    OperationInstruments for KernelsService<C, I, Sel, Ops, Fns>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        self.functions.instruments()
    }
}

impl<C, I, Sel: SelectExecution, Ops, Fns>
    crate::operator_catalog::concepts::select_execution::interface::SelectWorker
    for KernelsService<C, I, Sel, Ops, Fns>
{
    fn select_execution(&self) -> &impl SelectExecution {
        &self.select
    }
}

/// Whether an empty-width distinct select has already emitted its single empty row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyEmit {
    /// No empty row emitted yet.
    NoneYet,
    /// One empty row has already been emitted.
    Emitted,
}

/// Active output column ordinals participating in two-source `Select` deduplication, avoiding heap
/// allocation for the common `<= 4` column projections.
enum ActiveDedupCols {
    /// Up to four column ordinals stored inline on the stack.
    Inline {
        /// Inline storage of active column ordinals.
        cols: [ryo_table::ColumnNumber; 4],
        /// Number of populated entries in `cols` (`0..=4`).
        len: ryo_table::Count,
    },
    /// Heap fallback for projections wider than four non-elided columns.
    Spilled(Vec<ryo_table::ColumnNumber>),
}

impl ActiveDedupCols {
    /// Collect output column ordinals for deduplication, eliding `CellKind::File` when `elide_file`.
    fn collect(
        values: &[Scalar],
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Self {
        let elide_file =
            phase == crate::kernels::concepts::band::schema::PairPhase::SingleFileClean;
        let mut inline = [ryo_table::ColumnNumber::from(0_u32); 4];
        let mut len = 0_usize;
        let mut spilled: Option<Vec<ryo_table::ColumnNumber>> = None;
        for (idx, expr) in values.iter().enumerate() {
            let Ok(col_u32) = u32::try_from(idx) else {
                continue;
            };
            let is_file = matches!(expr, Scalar::Column(_, _, ryo_table::CellKind::File));
            if elide_file && is_file {
                continue;
            }
            let col = ryo_table::ColumnNumber::from(col_u32);
            if let Some(vec) = &mut spilled {
                vec.push(col);
            } else if let Some(slot) = inline.get_mut(len) {
                *slot = col;
                len += 1;
            } else {
                let mut vec = Vec::with_capacity(values.len());
                vec.extend_from_slice(&inline);
                vec.push(col);
                spilled = Some(vec);
            }
        }
        if let Some(vec) = spilled {
            Self::Spilled(vec)
        } else {
            if len == 0 && !values.is_empty() {
                len = 1;
            }
            Self::Inline {
                cols: inline,
                len: ryo_table::Count::from(len),
            }
        }
    }

    /// Borrow the active column ordinals as a contiguous slice.
    fn as_slice(&self) -> &[ryo_table::ColumnNumber] {
        match self {
            Self::Inline { cols, len } => cols.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Spilled(vec) => vec.as_slice(),
        }
    }
}

/// Result of advancing a two-source `Select` keyed partner pushdown state machine.
enum PairProbeOutcome<T> {
    /// Suspended awaiting upstream node execution.
    NeedNode(PlanNodeId),
    /// Completed with a restricted owned partner table.
    Restricted(T),
    /// Partner could not be restricted; fall back to standard pull.
    Fallback,
}

/// Tracks whether the reusable `DistinctRows` scratch has been cleared for the current `Select`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeenState {
    /// Scratch still holds entries from an earlier step.
    Dirty,
    /// Scratch has already been cleared for this step.
    Cleared,
}

impl SeenState {
    /// Clear `seen` at most once per `Select` evaluation.
    fn ensure_clear(&mut self, seen: &mut crate::run::concepts::row_groups::schema::DistinctRows) {
        if *self == Self::Dirty {
            *self = Self::Cleared;
            crate::run::concepts::resources::service::clear(seen);
        }
    }
}

/// Outcome of resolving a two-source `Select` partner reader.
enum PairPartner<'r, Store>
where
    Store: Tables + 'r,
{
    /// Partner reader is ready with an optional pre-bucketed column.
    Ready {
        /// Opened partner reader.
        reader: Store::Reader<'r>,
        /// Optional bucketed column ordinal on the partner reader.
        bucket: Option<ryo_table::ColumnNumber>,
    },
    /// Evaluation must suspend or finish immediately.
    Suspend(KernelProgress),
}

/// Descent inputs shared by `descend_pair_anti` and `descend_pair_select`.
struct PairDescent<'r, S>
where
    S: Tables,
{
    /// Target derived node ID.
    target_id: PlanNodeId,
    /// Bound target node metadata.
    target_node: &'r BoundNode,
    /// Output column on `target_node` restricted to `keys`.
    target_col: ryo_table::ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    keys: S::DistinctKeys,
    /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
    policy: NullKeyPolicy,
}

/// Descent inputs for `descend_partition_subgraph`.
struct SubgraphDescent<S>
where
    S: Tables,
{
    /// Output node ID of the closed partition-keyed subgraph.
    target_id: PlanNodeId,
    /// Output column on `target_id` restricted to `keys`.
    target_col: ryo_table::ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    keys: S::DistinctKeys,
    /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
    policy: NullKeyPolicy,
}

/// Metadata identifying one unwinding restricted two-source select frame.
#[derive(Clone, Copy)]
struct RestrictedSelectFrame<'r> {
    /// Plan node ID of this derived select.
    id: PlanNodeId,
    /// Bound node of this derived select.
    node: &'r BoundNode,
    /// Authored arguments of this derived select.
    args: &'r SelectArguments,
    /// Companion input ordinal to resolve next.
    other_source: SourceOrdinal,
}

/// Bundled recipe, arguments, and bucket/phase metadata for one select execution.
#[derive(Clone, Copy)]
struct SelectSpec<'a> {
    /// Bound selection recipe.
    select: &'a Selection,
    /// Authored select arguments (probe mark, count mark).
    args: &'a SelectArguments,
    /// Logical column already bucket-filtered by `select_bucket` for each source, if any.
    bucketed: [Option<ryo_table::ColumnNumber>; 2],
    /// Single-file vs cross-file execution phase.
    phase: crate::kernels::concepts::band::schema::PairPhase,
    /// Piece-routing reach for each candidate key column (`EveryPiece` on single-file).
    reaches: [ryo_table::KeyReach; 2],
}

/// Resolve piece-routing `KeyReach` for the columns probed by `candidates` on cross-file tables.
fn select_candidate_reaches<Store>(
    store: &Store,
    candidates: &operators::select::types::Candidates,
    tables: &[Option<&Store::Table>; 2],
) -> [ryo_table::KeyReach; 2]
where
    Store: Tables,
{
    match candidates {
        operators::select::types::Candidates::Literal { column, .. }
        | operators::select::types::Candidates::Member { column, .. } => [
            tables[0].map_or(ryo_table::KeyReach::EveryPiece, |tbl| {
                store.reach(tbl, *column)
            }),
            ryo_table::KeyReach::EveryPiece,
        ],
        operators::select::types::Candidates::Pair { left, right } => [
            tables[0].map_or(ryo_table::KeyReach::EveryPiece, |tbl| {
                store.reach(tbl, *left)
            }),
            tables[1].map_or(ryo_table::KeyReach::EveryPiece, |tbl| {
                store.reach(tbl, *right)
            }),
        ],
        operators::select::types::Candidates::All => [ryo_table::KeyReach::EveryPiece; 2],
    }
}

/// Prepared candidate scan choice and residual compiled checks for a non-band select.
struct SelectScanPlan<'a, C> {
    /// Effective candidate scan (falls back to `Candidates::All` when already bucketed).
    candidates: &'a operators::select::types::Candidates,
    /// Compiled residual predicate checks.
    checks: Vec<crate::kernels::concepts::flat_eval::schema::FlatCheck<'a, C>>,
}

/// Choose effective candidates and compile residual checks, stripping constraints already
/// guaranteed by `select_bucket` or `open_candidates`.
fn plan_select_scan<'a, C>(
    select: &'a Selection,
    input_count: ryo_table::Count,
    bucketed_first: Option<ryo_table::ColumnNumber>,
    columns: &'a [Vec<C>],
) -> SelectScanPlan<'a, C>
where
    C: ColumnRead,
{
    use crate::kernels::concepts::flat_eval::service::compile_checks;
    use crate::operator_catalog::collections::operators::select::types::Candidates;
    use crate::operator_catalog::concepts::select_execution::types::{
        ColumnWordsMatch, Fallibility,
    };
    let is_single = usize::from(input_count) == 1;
    let skip_bucket_index = is_single
        && bucketed_first.is_some_and(|b_col| match &select.candidates {
            Candidates::Literal { column, .. } | Candidates::Member { column, .. } => {
                *column == b_col
            }
            Candidates::All | Candidates::Pair { .. } => false,
        });
    let candidates = if skip_bucket_index {
        &Candidates::All
    } else {
        &select.candidates
    };
    let pure = select.condition.fallibility() == Fallibility::Pure;
    if !matches!(select.condition, Scalar::And(..)) {
        if pure
            && is_single
            && let Some(b_col) = bucketed_first
            && select.condition.column_symbol_constraint(0.into(), b_col)
                == ColumnWordsMatch::Matched
        {
            return SelectScanPlan {
                candidates,
                checks: Vec::new(),
            };
        }
        return SelectScanPlan {
            candidates,
            checks: compile_checks(&[&select.condition], columns),
        };
    }
    let mut conjuncts = Vec::new();
    select.condition.flatten_conjuncts(&mut conjuncts);
    if pure
        && is_single
        && let Some(b_col) = bucketed_first
    {
        conjuncts.retain(|conj| {
            conj.column_symbol_constraint(0.into(), b_col) != ColumnWordsMatch::Matched
        });
    }
    SelectScanPlan {
        candidates,
        checks: compile_checks(&conjuncts, columns),
    }
}

impl<C, I, Sel, Ops, Fns> ScalarFamily for KernelsService<C, I, Sel, Ops, Fns> {
    type Selection = Fns;
}

impl<C: Compare, I, Sel, Ops, Fns> KernelBinding for KernelsService<C, I, Sel, Ops, Fns> {
    fn bind(
        &self,
        function: Function,
        right: ryo_symbols::TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.compare.bind(function, right)
    }
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        self.compare.bind_globs(patterns)
    }
}

impl<
    C: Compare + Clone + Send + Sync,
    I: Instruments,
    Sel: Clone + Send + Sync,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelection<ScalarFunctions<I, Fns>> + Clone + Send + Sync,
> KernelsService<C, I, Sel, Ops, Fns>
{
    /// Use the catalog's operator definitions and the binder's scalar selection for this worker.
    pub fn new(
        catalog: &impl operators::interface::OperatorSelection<Items = Ops>,
        compare: C,
        select: Sel,
        instruments: I,
    ) -> Self
    where
        C: ScalarBindings<Selection = Fns>,
        Self: KernelPrepare,
    {
        let items = compare.selected_functions().clone();
        Self {
            compare,
            select,
            operators: catalog.selected_operators().clone(),
            functions: ScalarFunctions::new(items, instruments),
        }
    }

    /// Open an already-materialized or non-node input `(owner, ordinal)` into `slot`.
    fn pull_ready<'t, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<Store::Reader<'t>, OperatorFault>
    where
        Store: Tables + 't,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        match self.resolve_input(run, owner, ordinal, slot)? {
            ResolvedInput::Ready(reader) => Ok(reader),
            ResolvedInput::Fact(fact) => {
                let reader = if run.buffers.as_ref().fills.contains(&fact.relation) {
                    read_filled_fact(run.buffers, run.inputs, fact, slot)?
                } else {
                    let start = self
                        .functions
                        .instruments()
                        .enter(crate::run::constants::FILL.into());
                    let filled =
                        fill_and_read_fact(run.buffers, run.inputs, run.resources, fact, slot);
                    self.functions
                        .instruments()
                        .leave(start, &execute::fill_rows_count(&filled));
                    filled?
                };
                count_input(&mut run.rows_in, reader.rows());
                Ok(reader)
            }
            ResolvedInput::Node(producer) => open_node_input(run, owner, ordinal, producer, slot),
        }
    }

    /// Pull all `0..handles.len()` already-materialized inputs of `owner` into `handles`.
    fn pull_all<'t, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        owner: PlanNodeId,
        handles: &'t [OnceCell<Store::Table>],
    ) -> Result<Vec<Store::Reader<'t>>, OperatorFault>
    where
        Store: Tables + 't,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let mut readers = Vec::with_capacity(handles.len());
        for (ord, slot) in handles.iter().enumerate() {
            readers.push(self.pull_ready(run, owner, ord.into(), slot)?);
        }
        Ok(readers)
    }

    /// Ensure `run.primary_reader` is open and counted for `(owner, ordinal)`, or request its node.
    fn ensure_primary<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        if let Some(reader) = run.primary_reader.as_ref() {
            if state.primary_counted == PrimaryCount::Pending {
                count_input(&mut run.rows_in, reader.rows());
                state.primary_counted = PrimaryCount::Counted;
            }
            return Ok(None);
        }
        if let Some(id) = execute::missing_node(run, owner, ordinal)? {
            return Ok(Some(id));
        }
        let slot = &run.frame_slots[0];
        run.primary_reader = Some(self.pull_ready(run, owner, ordinal, slot)?);
        state.primary_counted = PrimaryCount::Counted;
        Ok(None)
    }

    /// Ensure a non-empty primary input, returning `Some(NeedNode | Done)` if suspended or empty.
    fn ensure_nonempty_primary<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<Option<KernelProgress>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        if let Some(id) = self.ensure_primary(run, owner, ordinal, state)? {
            return Ok(Some(KernelProgress::NeedNode(id)));
        }
        if run
            .primary_reader
            .as_ref()
            .is_some_and(|reader| usize::from(reader.rows()) == 0)
        {
            run.output = NodeTable::Empty;
            return Ok(Some(KernelProgress::Done));
        }
        Ok(None)
    }

    /// Close any open antijoin probe span stored in `state`.
    fn leave_probe<Store>(&self, state: &mut KernelState<'_, Store, I::Start>)
    where
        Store: Tables,
    {
        if let Some(span) = state.probe_span.take() {
            self.functions.instruments().leave(span, &[]);
        }
    }

    /// Evaluate one bound expression against row cursors using `self.compare`.
    fn evaluate_row<Col>(
        &self,
        term: &Scalar,
        columns: &[Vec<Col>],
        rows: &[RowNumber],
        answers: &mut crate::compare::types::AnswerBank,
        res: &mut impl ScalarWords,
    ) -> Result<ScalarCell, OperatorFault>
    where
        Col: ColumnRead,
    {
        Ok(match term {
            Scalar::Column(source, col, kind) => {
                ScalarCell(*kind, read_row_cell(columns, rows, *source, *col)?)
            }
            Scalar::Value(kind, word) => ScalarCell(*kind, *word),
            Scalar::And(left, right) => ScalarCell::from(
                verdict(self.evaluate_row(left, columns, rows, answers, res)?)
                    == PredicateOutcome::Holds
                    && verdict(self.evaluate_row(right, columns, rows, answers, res)?)
                        == PredicateOutcome::Holds,
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                verdict(self.evaluate_row(left, columns, rows, answers, res)?)
                    == PredicateOutcome::Holds
                    || verdict(self.evaluate_row(right, columns, rows, answers, res)?)
                        == PredicateOutcome::Holds,
            ),
            Scalar::Not(value) => ScalarCell::from(
                verdict(self.evaluate_row(value, columns, rows, answers, res)?)
                    == PredicateOutcome::Fails,
            ),
            Scalar::Compare(op, left, right) => {
                let lv = self.evaluate_row(left, columns, rows, answers, res)?;
                let rv = self.evaluate_row(right, columns, rows, answers, res)?;
                compare_cells(*op, left, right, lv, rv, res)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_row(left, columns, rows, answers, res)?;
                let mut hit = false;
                for entry in items {
                    let alt = self.evaluate_row(entry, columns, rows, answers, res)?;
                    if compare(subject, alt, res) == Some(std::cmp::Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_row(left, columns, rows, answers, res)?;
                crate::compare::service::evaluate_member_set(subject, *kind, set, *neg, res)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_row(left, columns, rows, answers, res)?;
                test_scalar(test, value, *scope, Some(answers), res)
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_row(argument, columns, rows, answers, res)?;
                }
                return Err(OperatorFault::InvalidPattern(Box::new(
                    crate::operator_catalog::errors::InvalidPatternFault {
                        pattern: pattern.clone(),
                        reason: reason.as_ref().clone(),
                    },
                )));
            }
            Scalar::Call(function, arguments) => {
                let item = self.functions.scalar_function(*function)?;
                match item.operation {
                    FunctionOperation::MakeText(write) => {
                        let mut values = Vec::with_capacity(arguments.len());
                        for argument in arguments {
                            values.push(self.evaluate_row(argument, columns, rows, answers, res)?);
                        }
                        self.functions.make_text(write, &values, res)?
                    }
                    FunctionOperation::Predicate(_) => {
                        let [left_arg, right_arg] = arguments.as_slice() else {
                            return Err(OperatorFault::WrongBinding);
                        };
                        let left = self.evaluate_row(left_arg, columns, rows, answers, res)?;
                        let right = self.evaluate_row(right_arg, columns, rows, answers, res)?;
                        let mode = PredicateMode::from(item.name);
                        if mode == PredicateMode::TextOnly && spelling_id(right).is_none() {
                            return Ok(ScalarCell::from(false));
                        }
                        // The selected capability determines cache eligibility. Key and bind
                        // by the requested name so the binder applies the mapping only once.
                        if matches!(mode, PredicateMode::Pattern | PredicateMode::Patterns) {
                            return self
                                .evaluate_dynamic_pattern(*function, left, right, answers, res);
                        }
                        let test = self
                            .compare
                            .bind(*function, spelling(right, res).0.as_ref().into())?;
                        ScalarCell::from(matched(left, &test, res))
                    }
                }
            }
        })
    }

    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    fn evaluate_dynamic_pattern(
        &self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut crate::compare::types::AnswerBank,
        res: &mut impl ScalarWords,
    ) -> Result<ScalarCell, OperatorFault> {
        let Some(slot) =
            crate::compare::service::lookup_dynamic_pattern_slot(function, right, answers, res)
        else {
            let test = self
                .compare
                .bind(function, spelling(right, res).0.as_ref().into())?;
            return Ok(ScalarCell::from(matched(left, &test, res)));
        };
        if slot.state == crate::compare::service::DynamicPatternState::Missing {
            let compiled = self.compare.bind(
                function,
                ryo_symbols::Lookup::text(res.symbols(), slot.key.symbol),
            )?;
            crate::compare::service::store_dynamic_pattern(answers, slot.key, slot.scope, compiled);
        }
        if let Some(cell) = crate::compare::service::eval_cached_dynamic_pattern(
            answers, slot.key, slot.scope, left, res,
        ) {
            return Ok(cell);
        }
        let test = self.compare.bind(
            function,
            ryo_symbols::Lookup::text(res.symbols(), slot.key.symbol),
        )?;
        Ok(ScalarCell::from(matched(left, &test, res)))
    }

    /// Execute a distinct two-source select using sorted-band or pushdown equijoin.
    #[inline(never)]
    fn run_select_pair_distinct<S, Store>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut LazyWriter<'_, Store>,
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault>
    where
        S: TableRead,
        Store: Tables,
    {
        use crate::kernels::concepts::band::schema::PairContext;
        use crate::kernels::concepts::flat_eval::service::eval_proj;
        let select = spec.select;
        let columns = inputs
            .iter()
            .map(ReadColumns::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let width = select.values.len();
        let mut projections = None;
        let mut fields = Vec::new();
        let mut active_dedup_cols: Option<ActiveDedupCols> = None;
        let mut seen_cleared = false;
        let mut empty_emit = EmptyEmit::NoneYet;
        let seen = &mut *scratch.seen;
        let answers = &mut *scratch.answers;
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, &columns, rows, answers, resources)
        };
        let ctx = PairContext {
            columns: &columns,
            bucketed: spec.bucketed,
            phase: spec.phase,
            reaches: spec.reaches,
        };
        let outcome = self.run_pair(
            select,
            &spec.args.probe,
            inputs,
            ctx,
            &mut eval,
            &mut |pair, eval_fn| {
                if width == 0 {
                    if empty_emit == EmptyEmit::Emitted {
                        return Ok(());
                    }
                    empty_emit = EmptyEmit::Emitted;
                    writer.row(&[]);
                    return Ok(());
                }
                if !seen_cleared {
                    seen_cleared = true;
                    crate::run::concepts::resources::service::clear(seen);
                }
                let projs = projections
                    .get_or_insert_with(|| self.compile_projections(&select.values, &columns));
                if fields.is_empty() {
                    let out = open_lazy(writer);
                    fields.extend(
                        std::iter::repeat_with(|| ryo_table::TableFill::take(out)).take(width),
                    );
                }
                let active = active_dedup_cols
                    .get_or_insert_with(|| ActiveDedupCols::collect(&select.values, spec.phase));
                let row_index = fields.first().map_or(0_usize, Vec::len);
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    let word = eval_proj(proj, &pair, eval_fn)?;
                    field.push(word);
                }
                let next_row = RowNumber::from(
                    u32::try_from(row_index).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                );
                let dup = crate::run::concepts::resources::service::first_output_fields(
                    seen,
                    &fields,
                    active.as_slice(),
                    next_row,
                );
                if dup == crate::run::concepts::row_groups::schema::Occurrence::Repeated {
                    for field in &mut fields {
                        let _discarded = field.pop();
                    }
                }
                Ok(())
            },
        );
        if !fields.is_empty() {
            let out = open_lazy(writer);
            for mut field in fields {
                if outcome.is_err() {
                    field.clear();
                }
                ryo_table::TableFill::column(out, field);
            }
        }
        outcome
    }

    /// Execute a two-source select using sorted-band or pushdown equijoin when eligible.
    fn run_select_pair<S, Store>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut LazyWriter<'_, Store>,
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault>
    where
        S: TableRead,
        Store: Tables,
    {
        use crate::kernels::concepts::band::schema::{BandHandled, PairContext};
        use crate::kernels::concepts::flat_eval::service::eval_proj;
        use crate::operator_catalog::collections::operators::select::types::Multiplicity;
        use crate::operator_catalog::concepts::select_execution::types::Fallibility;
        let select = spec.select;
        if inputs.len() != 2 || select.condition.fallibility() == Fallibility::Fallible {
            return Ok(BandHandled::Fallback);
        }
        if select.multiplicity == Multiplicity::Distinct {
            return self.run_select_pair_distinct(spec, inputs, resources, writer, scratch);
        }
        let columns = inputs
            .iter()
            .map(ReadColumns::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let width = select.values.len();
        let mut projections = None;
        let mut fields = Vec::new();
        let answers = &mut *scratch.answers;
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, &columns, rows, answers, resources)
        };
        let ctx = PairContext {
            columns: &columns,
            bucketed: spec.bucketed,
            phase: spec.phase,
            reaches: spec.reaches,
        };
        let outcome = self.run_pair(
            select,
            &spec.args.probe,
            inputs,
            ctx,
            &mut eval,
            &mut |pair, eval_fn| {
                if width == 0 {
                    writer.row(&[]);
                    return Ok(());
                }
                let projs = projections
                    .get_or_insert_with(|| self.compile_projections(&select.values, &columns));
                if fields.is_empty() {
                    let out = open_lazy(writer);
                    fields.extend(
                        std::iter::repeat_with(|| ryo_table::TableFill::take(out)).take(width),
                    );
                }
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    let word = eval_proj(proj, &pair, eval_fn)?;
                    field.push(word);
                }
                Ok(())
            },
        );
        if !fields.is_empty() {
            let out = open_lazy(writer);
            for mut field in fields {
                if outcome.is_err() {
                    field.clear();
                }
                ryo_table::TableFill::column(out, field);
            }
        }
        outcome
    }

    /// Return single-source distinct columns when `select` does not need multi-source deduplication.
    fn unique_columns_for_select<'a, S>(
        select: &Selection,
        inputs: &'a [S],
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Result<Option<Vec<S::Cursor<'a>>>, OperatorFault>
    where
        S: TableRead,
    {
        if inputs.len() > 1
            && select.multiplicity == operators::select::types::Multiplicity::Distinct
        {
            return Ok(None);
        }
        select_kernel::distinct_columns(select, inputs, Self::pair_file_domain(phase))
    }

    /// Map a pair execution phase to its single-file elision domain.
    const fn pair_file_domain(
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> crate::operator_catalog::concepts::arguments::types::FileDomain {
        match phase {
            crate::kernels::concepts::band::schema::PairPhase::SingleFileClean => {
                crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
            }
            crate::kernels::concepts::band::schema::PairPhase::SingleFile
            | crate::kernels::concepts::band::schema::PairPhase::CrossFile => {
                crate::operator_catalog::concepts::arguments::types::FileDomain::General
            }
        }
    }

    /// Return `Repeated` when `unique` columns already saw `current` in this step.
    fn check_unique_repeated<Col>(
        unique: Option<&[Col]>,
        current: &[RowNumber],
        seen_state: &mut SeenState,
        seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
    ) -> Result<crate::run::concepts::row_groups::schema::Occurrence, OperatorFault>
    where
        Col: ColumnRead,
    {
        if unique.is_none() {
            return Ok(crate::run::concepts::row_groups::schema::Occurrence::First);
        }
        seen_state.ensure_clear(seen);
        select_kernel::is_repeated(unique, current, seen)
    }

    /// Emit a zero-width row into `writer`, deduplicating when `mode` is `Multiplicity::Distinct`.
    fn emit_empty_width<Store>(
        writer: &mut LazyWriter<'_, Store>,
        mode: operators::select::types::Multiplicity,
        empty_emit: &mut EmptyEmit,
    ) where
        Store: Tables,
    {
        if mode == operators::select::types::Multiplicity::All || *empty_emit == EmptyEmit::NoneYet
        {
            *empty_emit = EmptyEmit::Emitted;
            writer.row(&[]);
        }
    }

    /// Visit rows in source order; a two-source semijoin stops consuming partners after the first match.
    fn run_select<S, Store>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut LazyWriter<'_, Store>,
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<(), OperatorFault>
    where
        Sel: SelectExecution,
        S: TableRead,
        Store: Tables,
    {
        self.select_rows(inputs, || {
            if self.run_select_pair(spec, inputs, resources, writer, scratch)?
                == crate::kernels::concepts::band::schema::BandHandled::Handled
            {
                return Ok(());
            }
            self.run_select_general(spec, inputs, resources, writer, scratch)
        })
    }

    /// General candidate-scan `Select` loop used when pair fast paths are ineligible.
    fn run_select_general<S, Store>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut LazyWriter<'_, Store>,
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<(), OperatorFault>
    where
        Sel: SelectExecution,
        S: TableRead,
        Store: Tables,
    {
        use crate::kernels::concepts::flat_eval::{
            schema::FlatVerdict,
            service::{eval_checks, eval_proj},
        };
        use crate::operator_catalog::collections::operators::select::types::Multiplicity;
        use crate::run::concepts::row_groups::schema::Occurrence;
        let select = spec.select;
        let columns = inputs
            .iter()
            .map(ReadColumns::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let multi_distinct = inputs.len() > 1 && select.multiplicity == Multiplicity::Distinct;
        let unique = Self::unique_columns_for_select(select, inputs, spec.phase)?;
        let width = select.values.len();
        let (mut projections, mut fields, mut active_dedup_cols) = (None, Vec::new(), None);
        let (mut seen_state, mut empty_emit, mut last_hit) =
            (SeenState::Dirty, EmptyEmit::NoneYet, RowHit::Miss);
        let plan = plan_select_scan(select, inputs.len().into(), spec.bucketed[0], &columns);
        let mut scan = self.select.open_candidates(
            plan.candidates,
            &spec.args.probe,
            inputs,
            spec.reaches,
            spec.phase,
        )?;
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, &columns, rows, scratch.answers, resources)
        };
        let outcome = (|| -> Result<(), OperatorFault> {
            while let Some(current) = scan.next_candidate(last_hit)? {
                if !plan.checks.is_empty()
                    && eval_checks(&plan.checks, current, &mut eval)? == FlatVerdict::Fails
                {
                    last_hit = RowHit::Miss;
                    continue;
                }
                last_hit = RowHit::Hit;
                if Self::check_unique_repeated(
                    unique.as_deref(),
                    current,
                    &mut seen_state,
                    scratch.seen,
                )? == Occurrence::Repeated
                {
                    continue;
                }
                if width == 0 {
                    let mode = if multi_distinct {
                        Multiplicity::Distinct
                    } else {
                        Multiplicity::All
                    };
                    Self::emit_empty_width(writer, mode, &mut empty_emit);
                    continue;
                }
                let projs = projections
                    .get_or_insert_with(|| self.compile_projections(&select.values, &columns));
                if fields.is_empty() {
                    let out = open_lazy(writer);
                    fields.extend(
                        std::iter::repeat_with(|| ryo_table::TableFill::take(out)).take(width),
                    );
                }
                let row_index = fields.first().map_or(0_usize, Vec::len);
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    field.push(eval_proj(proj, current, &mut eval)?);
                }
                if multi_distinct {
                    seen_state.ensure_clear(scratch.seen);
                    let active = active_dedup_cols.get_or_insert_with(|| {
                        ActiveDedupCols::collect(&select.values, spec.phase)
                    });
                    let next = RowNumber::from(
                        u32::try_from(row_index).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    if crate::run::concepts::resources::service::first_output_fields(
                        scratch.seen,
                        &fields,
                        active.as_slice(),
                        next,
                    ) == Occurrence::Repeated
                    {
                        for field in &mut fields {
                            let _discarded = field.pop();
                        }
                    }
                }
            }
            Ok(())
        })();
        if !fields.is_empty() {
            let out = open_lazy(writer);
            for mut field in fields {
                if outcome.is_err() {
                    field.clear();
                }
                ryo_table::TableFill::column(out, field);
            }
        }
        outcome
    }

    /// Run a restricted select for keyed antijoin probing over already-opened source readers.
    fn finish_restricted_select<D, S, P, R>(
        &self,
        run: &mut Evaluation<'_, D, S, P, R>,
        probe: SelectProbe<'_, S>,
        readers: &[S::Reader<'_>],
        handles: &[OnceCell<S::Table>],
    ) -> Result<Option<S::Table>, OperatorFault>
    where
        Sel: SelectExecution,
        S: Tables,
        P: PlanInputs<S>,
        R: Resources<Instruments = P::Instruments>,
    {
        let SelectProbe {
            id,
            node,
            selection_key,
            keys,
        } = probe;
        let term = selection_key.term;
        let Some(filtered) =
            keyed::gather_select_input(run.buffers, id, node, term, keys, readers)?
        else {
            return Ok(None);
        };
        let bound = bound_node(run.program, id)?;
        let step = if let Some(found) = cached_recipe(run.buffers, id, bound) {
            found
        } else {
            let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
            let built = self.prepare(
                run.program,
                id,
                &shapes,
                run.inputs.kind_words(),
                run.resources.symbols(),
            )?;
            store_recipe(run.buffers, id, bound, built)?
        };
        let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
            run.buffers.as_mut().store.release(filtered);
            return Err(OperatorFault::WrongOperation);
        };
        let result = {
            let state = run.buffers.as_mut();
            let slot_res = state
                .prepared
                .get(&id)
                .copied()
                .ok_or(OperatorFault::NotRun)
                .and_then(|slot| {
                    state
                        .prepared_shapes
                        .get(slot.0)
                        .ok_or(OperatorFault::NotRun)
                });
            match slot_res {
                Ok(prepared) => {
                    let next_readers = keyed::open_restricted_readers(
                        &state.store,
                        handles,
                        term.source,
                        &filtered,
                    );
                    let mut out = lazy_writer_from(&mut state.store, prepared, 0.into());
                    let mut scratch = crate::kernels::schema::SelectScratch {
                        seen: &mut state.projected,
                        answers: &mut state.answers,
                    };
                    let outcome = self.run_select(
                        SelectSpec {
                            select: selection,
                            args: selection_key.arguments,
                            bucketed: [None, None],
                            phase: crate::kernels::concepts::band::schema::PairPhase::SingleFile,
                            reaches: [ryo_table::KeyReach::EveryPiece; 2],
                        },
                        &next_readers,
                        run.resources,
                        &mut out,
                        &mut scratch,
                    );
                    finish_lazy_table(out, outcome)
                }
                Err(fault) => Err(fault),
            }
        };
        run.buffers.as_mut().store.release(filtered);
        result.map(Some)
    }

    /// Write and publish a select result over opened `sources`, timing any probed band.
    fn finish_select_readers<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        select: &Selection,
        args: &SelectArguments,
        sources: &[Store::Reader<'_>],
        bucketed: [Option<ryo_table::ColumnNumber>; 2],
        reaches: [ryo_table::KeyReach; 2],
    ) -> Result<KernelProgress, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let phase = match run.inputs.phase() {
            crate::run::types::RunPhase::File(_) => {
                if bound_node(run.program, run.node).is_ok_and(|bound| {
                    bound.profile.file_domain == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
                }) {
                    crate::kernels::concepts::band::schema::PairPhase::SingleFileClean
                } else {
                    crate::kernels::concepts::band::schema::PairPhase::SingleFile
                }
            }
            crate::run::types::RunPhase::AfterLastFile(_) => {
                crate::kernels::concepts::band::schema::PairPhase::CrossFile
            }
        };
        let band = matches!(args.probe, ProbeMark::Probed(_)).then(|| {
            self.functions
                .instruments()
                .enter(crate::kernels::constants::SELECT_BAND.into())
        });
        let result = {
            let state = run.buffers.as_mut();
            let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
            let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let mut out = lazy_writer_from(&mut state.store, prepared, 0.into());
            let mut scratch = crate::kernels::schema::SelectScratch {
                seen: &mut state.projected,
                answers: &mut state.answers,
            };
            let answer = self.run_select(
                SelectSpec {
                    select,
                    args,
                    bucketed,
                    phase,
                    reaches,
                },
                sources,
                run.resources,
                &mut out,
                &mut scratch,
            );
            if let Some(start) = band {
                self.functions.instruments().leave(start, &[]);
            }
            self.finish_lazy(out, answer)?
        };
        Publication::publish_optional(run, result);
        Ok(KernelProgress::Done)
    }

    /// Descend one `Form::Anti` node during two-source `Select` keyed partner restriction.
    fn descend_pair_anti<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        anti_args: &'r AntijoinArguments,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        use crate::prepare::types::Producer;
        use crate::run::concepts::writers::service::gather_keys_ordered;
        let PairDescent {
            target_id,
            target_node,
            target_col,
            keys,
            policy,
        } = descent;
        if let Some(missing) = execute::missing_node(run, target_id, 0.into())? {
            probe.phase = Some(PairProbePhase::Descend {
                target_id,
                target_col,
                keys,
                policy,
            });
            return Ok(Some(missing));
        }
        let left_slot = OnceCell::new();
        let left_reader = self.pull_ready(run, target_id, 0.into(), &left_slot)?;
        let source_rows = usize::from(left_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(left_shape) = target_node.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_left = gather_keys_ordered(
            run.buffers,
            left_shape,
            &left_reader,
            target_col,
            keys,
            policy,
        )?;
        let filtered_rows = run.buffers.as_ref().store.read(&filtered_left).rows();
        if usize::from(filtered_rows) == 0 {
            WorkerMemo::counted(run.buffers, target_id);
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(filtered_left),
            });
            return Ok(None);
        }
        let next_descend = if let (
            Some(left_name),
            Some(right_name),
            Some(Producer::Node(right_id)),
            Some(right_shape),
        ) = (
            anti_args.left_on.first(),
            anti_args.right_on.first(),
            target_node.producers.get(1),
            target_node.source_shapes.get(1),
        ) {
            let left_on = left_shape.ordinal(left_name)?;
            let right_on = right_shape.ordinal(right_name)?;
            (self.pair_probe_eligibility(
                run.program,
                run.buffers,
                &run.inputs.phase(),
                *right_id,
                right_on,
                filtered_rows,
            )? == crate::kernels::concepts::keyed::schema::ProbeEligibility::Eligible)
                .then(|| {
                    let next_keys = run.buffers.as_ref().store.each_key(&filtered_left, left_on);
                    (*right_id, right_on, next_keys)
                })
        } else {
            None
        };
        probe.stack.push(PendingPairFrame::Anti {
            id: target_id,
            node: target_node,
            args: anti_args,
            filtered_left,
        });
        probe.phase = Some(match next_descend {
            Some((next_id, next_col, next_keys)) => PairProbePhase::Descend {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
                policy: NullKeyPolicy::KeepNull,
            },
            None => PairProbePhase::Unwind { current: None },
        });
        Ok(None)
    }

    /// Descend one two-source `Form::Select` node during `Select` keyed partner restriction.
    fn descend_pair_select<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        sel_key: crate::kernels::concepts::keyed::schema::SelectedKey<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        use crate::prepare::types::Producer;
        use crate::run::concepts::writers::service::gather_keys_ordered;
        let PairDescent {
            target_id,
            target_node,
            target_col,
            keys,
            policy,
        } = descent;
        let keyed_ord = sel_key.term.source;
        let other_ord = select_order::kept_ordinal(keyed_ord);
        if let Some(missing) = execute::missing_node(run, target_id, keyed_ord)? {
            probe.phase = Some(PairProbePhase::Descend {
                target_id,
                target_col,
                keys,
                policy,
            });
            return Ok(Some(missing));
        }
        let keyed_slot = OnceCell::new();
        let keyed_reader = self.pull_ready(run, target_id, keyed_ord, &keyed_slot)?;
        let source_rows = usize::from(keyed_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(keyed_shape) = target_node.source_shapes.get(usize::from(keyed_ord)) else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_source = gather_keys_ordered(
            run.buffers,
            keyed_shape,
            &keyed_reader,
            sel_key.term.column,
            keys,
            policy,
        )?;
        let filtered_rows = run.buffers.as_ref().store.read(&filtered_source).rows();
        if usize::from(filtered_rows) == 0 {
            run.buffers.as_mut().store.release(filtered_source);
            WorkerMemo::counted(run.buffers, target_id);
            let empty = keyed::empty_table_of(run.buffers, target_id, &target_node.shape)?;
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(empty),
            });
            return Ok(None);
        }
        let eq_next = if let (Some(step), Some(Producer::Node(other_id))) = (
            target_node.binding.as_ref(),
            target_node.producers.get(usize::from(other_ord)),
        ) && let BoundOperation::Select(inner_sel) = &step.as_ref().as_ref().data
            && let Some(eq_cols) =
                keyed::pair_equijoin_columns(inner_sel, other_ord, &target_node.source_shapes)
            && self.pair_probe_eligibility(
                run.program,
                run.buffers,
                &run.inputs.phase(),
                *other_id,
                eq_cols.partner,
                filtered_rows,
            )? == crate::kernels::concepts::keyed::schema::ProbeEligibility::Eligible
        {
            let next_keys = run
                .buffers
                .as_ref()
                .store
                .each_key(&filtered_source, eq_cols.kept);
            Some((*other_id, eq_cols.partner, next_keys))
        } else {
            None
        };
        probe.stack.push(PendingPairFrame::Select {
            id: target_id,
            node: target_node,
            args: sel_key.arguments,
            other_source: other_ord,
            filtered_source,
        });
        probe.phase = Some(match eq_next {
            Some((next_id, next_col, next_keys)) => PairProbePhase::Descend {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
                policy: NullKeyPolicy::SkipNull,
            },
            None => PairProbePhase::Unwind { current: None },
        });
        Ok(None)
    }

    /// Execute one restricted derived two-source select frame into a temporary owned table.
    fn run_restricted_pair_table<'t, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        frame: RestrictedSelectFrame<'_>,
        spec: SelectSpec<'_>,
        filtered_source: &'t Store::Table,
        other_read: Store::Reader<'t>,
    ) -> Result<Store::Table, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables + 't,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let st = run.buffers.as_mut();
        let slot = crate::run::concepts::writers::service::ensure_output_slot(
            st,
            frame.id,
            &frame.node.shape,
        );
        let Some(prepared) = st.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let filtered_read = st.store.read(filtered_source);
        let readers =
            select_order::order_pair_readers(frame.other_source, filtered_read, other_read);
        let mut out = lazy_writer_from(&mut st.store, prepared, 0.into());
        let mut scratch = crate::kernels::schema::SelectScratch {
            seen: &mut st.projected,
            answers: &mut st.answers,
        };
        let outcome = self.run_select(spec, &readers, run.resources, &mut out, &mut scratch);
        finish_lazy_table(out, outcome)
    }

    /// Unwind one `PendingPairFrame::Anti` frame, releasing its owned restricted tables.
    fn unwind_pair_anti<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        filtered_left: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let next = if let Some(right_owned) = current {
            let out = {
                let right_read = run.buffers.as_ref().store.read(&right_owned);
                self.finish_restricted_anti_elided(
                    run.buffers,
                    id,
                    node,
                    args,
                    &filtered_left,
                    &right_read,
                )
            };
            run.buffers.as_mut().store.release(right_owned);
            out
        } else {
            let slot = OnceCell::new();
            match self.pull_ready(run, id, 1.into(), &slot) {
                Ok(fallback) => self.finish_restricted_anti_elided(
                    run.buffers,
                    id,
                    node,
                    args,
                    &filtered_left,
                    &fallback,
                ),
                Err(fault) => Err(fault),
            }
        };
        run.buffers.as_mut().store.release(filtered_left);
        let table = next?;
        WorkerMemo::counted(run.buffers, id);
        Ok(table)
    }

    /// Unwind one `PendingPairFrame::Select` frame, releasing its owned restricted tables.
    fn unwind_pair_select<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        frame: RestrictedSelectFrame<'_>,
        filtered_source: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let step_result = if let Some(found) = cached_recipe(run.buffers, frame.id, frame.node) {
            Ok(found)
        } else {
            let shapes = frame.node.source_shapes.iter().collect::<Vec<_>>();
            self.prepare(
                run.program,
                frame.id,
                &shapes,
                run.inputs.kind_words(),
                run.resources.symbols(),
            )
            .and_then(|built| store_recipe(run.buffers, frame.id, frame.node, built))
        };
        let phase = if frame.node.profile.file_domain
            == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
        {
            crate::kernels::concepts::band::schema::PairPhase::SingleFileClean
        } else {
            crate::kernels::concepts::band::schema::PairPhase::SingleFile
        };
        let result = step_result.and_then(|step| {
            let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
                return Err(OperatorFault::WrongOperation);
            };
            let spec = SelectSpec {
                select: selection,
                args: frame.args,
                bucketed: [None, None],
                phase,
                reaches: [ryo_table::KeyReach::EveryPiece; 2],
            };
            if let Some(other_owned) = current.as_ref() {
                let other_read = run.buffers.as_ref().store.read(other_owned);
                self.run_restricted_pair_table(run, frame, spec, &filtered_source, other_read)
            } else {
                let slot = OnceCell::new();
                let other_read = self.pull_ready(run, frame.id, frame.other_source, &slot)?;
                self.run_restricted_pair_table(run, frame, spec, &filtered_source, other_read)
            }
        });
        if let Some(other_owned) = current {
            run.buffers.as_mut().store.release(other_owned);
        }
        run.buffers.as_mut().store.release(filtered_source);
        let table = result?;
        WorkerMemo::counted(run.buffers, frame.id);
        Ok(table)
    }

    /// Unwind one top frame of `probe.stack`, returning `NeedNode` if a fallback input is absent.
    fn unwind_one_pair_frame<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        probe: &mut PairProbeState<'r, Store>,
        current: Option<Store::Table>,
    ) -> Result<Option<PairProbeOutcome<Store::Table>>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        match probe.stack.last() {
            Some(PendingPairFrame::Anti { id: frame_id, .. }) => {
                let missing_id = *frame_id;
                if current.is_none()
                    && let Some(missing) = execute::missing_node(run, missing_id, 1.into())?
                {
                    probe.phase = Some(PairProbePhase::Unwind { current });
                    return Ok(Some(PairProbeOutcome::NeedNode(missing)));
                }
                let Some(PendingPairFrame::Anti {
                    id,
                    node,
                    args,
                    filtered_left,
                }) = probe.stack.pop()
                else {
                    return Err(OperatorFault::NotRun);
                };
                let table = self.unwind_pair_anti(run, id, node, args, filtered_left, current)?;
                probe.phase = Some(PairProbePhase::Unwind {
                    current: Some(table),
                });
                Ok(None)
            }
            Some(PendingPairFrame::Select {
                id: frame_id,
                other_source: frame_other,
                ..
            }) => {
                let (missing_id, missing_ord) = (*frame_id, *frame_other);
                if current.is_none()
                    && let Some(missing) = execute::missing_node(run, missing_id, missing_ord)?
                {
                    probe.phase = Some(PairProbePhase::Unwind { current });
                    return Ok(Some(PairProbeOutcome::NeedNode(missing)));
                }
                let Some(PendingPairFrame::Select {
                    id,
                    node,
                    args,
                    other_source,
                    filtered_source,
                }) = probe.stack.pop()
                else {
                    return Err(OperatorFault::NotRun);
                };
                let frame = RestrictedSelectFrame {
                    id,
                    node,
                    args,
                    other_source,
                };
                let table = self.unwind_pair_select(run, frame, filtered_source, current)?;
                probe.phase = Some(PairProbePhase::Unwind {
                    current: Some(table),
                });
                Ok(None)
            }
            None => Ok(Some(match current {
                Some(owned) => PairProbeOutcome::Restricted(owned),
                None => PairProbeOutcome::Fallback,
            })),
        }
    }

    /// Execute the restricted boundary `Select` of a closed partition-keyed subgraph.
    fn run_partition_entry_select<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        entry: &crate::kernels::concepts::subgraph::schema::PartitionEntry<'_>,
        filtered_source: &Store::Table,
    ) -> Result<Option<Store::Table>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let step = if let Some(found) = cached_recipe(run.buffers, entry.entry_id, entry.entry_node)
        {
            found
        } else {
            let shapes = entry.entry_node.source_shapes.iter().collect::<Vec<_>>();
            let built = self.prepare(
                run.program,
                entry.entry_id,
                &shapes,
                run.inputs.kind_words(),
                run.resources.symbols(),
            )?;
            store_recipe(run.buffers, entry.entry_id, entry.entry_node, built)?
        };
        let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
            return Err(OperatorFault::WrongOperation);
        };
        let spec = SelectSpec {
            select: selection,
            args: entry.entry_args,
            bucketed: [None, None],
            phase: crate::kernels::concepts::band::schema::PairPhase::SingleFileClean,
            reaches: [ryo_table::KeyReach::EveryPiece; 2],
        };
        if entry.entry_node.producers.len() == 2 {
            let other_source = select_order::kept_ordinal(entry.keyed_source);
            let other_slot = OnceCell::new();
            let other_read = self.pull_ready(run, entry.entry_id, other_source, &other_slot)?;
            let frame = RestrictedSelectFrame {
                id: entry.entry_id,
                node: entry.entry_node,
                args: entry.entry_args,
                other_source,
            };
            self.run_restricted_pair_table(run, frame, spec, filtered_source, other_read)
                .map(Some)
        } else {
            let st = run.buffers.as_mut();
            let slot = crate::run::concepts::writers::service::ensure_output_slot(
                st,
                entry.entry_id,
                &entry.entry_node.shape,
            );
            let Some(prepared) = st.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let filtered_read = st.store.read(filtered_source);
            let mut out = lazy_writer_from(&mut st.store, prepared, 0.into());
            let mut scratch = crate::kernels::schema::SelectScratch {
                seen: &mut st.projected,
                answers: &mut st.answers,
            };
            let outcome = self.run_select(
                spec,
                &[filtered_read],
                run.resources,
                &mut out,
                &mut scratch,
            );
            self.finish_lazy(out, outcome)
        }
    }

    /// Restrict and install the boundary `Select` entry of a closed partition-keyed subgraph.
    fn descend_partition_subgraph<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        probe: &mut PairProbeState<'r, Store>,
        descent: SubgraphDescent<Store>,
        entry: crate::kernels::concepts::subgraph::schema::PartitionEntry<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        use crate::kernels::concepts::subgraph::interface::PartitionRestriction as _;
        use crate::kernels::concepts::subgraph::schema::SlotAvailability;
        use crate::kernels::concepts::subgraph::service::subgraph_slots_availability;
        use crate::prepare::types::StepScope;
        use crate::run::types::{NodeRows, TableHandle};
        let SubgraphDescent {
            target_id,
            target_col,
            keys,
            policy,
        } = descent;
        for ext_id in entry.external_nodes {
            if matches!(run.buffers.rows(*ext_id), NodeRows::Absent) {
                probe.phase = Some(PairProbePhase::Descend {
                    target_id,
                    target_col,
                    keys,
                    policy,
                });
                return Ok(Some(*ext_id));
            }
        }
        if subgraph_slots_availability(run.buffers, entry.subgraph_nodes)
            != SlotAvailability::Vacant
        {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let keyed_slot = OnceCell::new();
        let keyed_reader = self.pull_ready(run, entry.entry_id, entry.keyed_source, &keyed_slot)?;
        let filtered_source =
            match self.restrict_source(run.buffers, &entry, &keyed_reader, keys, policy)? {
                NodeTable::Absent => {
                    probe.phase = Some(PairProbePhase::Unwind { current: None });
                    return Ok(None);
                }
                NodeTable::Materialized(table) => table,
                NodeTable::Empty => {
                    self.install(
                        run.buffers,
                        entry.entry_id,
                        NodeTable::Empty,
                        StepScope::PerFile,
                    );
                    WorkerMemo::counted(run.buffers, entry.entry_id);
                    probe.phase = Some(PairProbePhase::RunSubgraph {
                        target_id,
                        subgraph_nodes: entry.subgraph_nodes,
                    });
                    return Ok(Some(target_id));
                }
            };
        let built_table = self.run_partition_entry_select(run, &entry, &filtered_source);
        run.buffers.as_mut().store.release(filtered_source);
        let installed = match built_table? {
            None => NodeTable::Empty,
            Some(table) => {
                if usize::from(run.buffers.as_ref().store.read(&table).rows()) == 0 {
                    run.buffers.as_mut().store.release(table);
                    NodeTable::Empty
                } else {
                    NodeTable::Materialized(TableHandle::Owned(table))
                }
            }
        };
        self.install(run.buffers, entry.entry_id, installed, StepScope::PerFile);
        WorkerMemo::counted(run.buffers, entry.entry_id);
        probe.phase = Some(PairProbePhase::RunSubgraph {
            target_id,
            subgraph_nodes: entry.subgraph_nodes,
        });
        Ok(Some(target_id))
    }

    /// Advance iterative keyed partner restriction for a two-source `Call::Select`.
    #[cold]
    #[inline(never)]
    fn advance_pair_probe<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        probe: &mut PairProbeState<'r, Store>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        loop {
            match probe.phase.take() {
                Some(PairProbePhase::Descend {
                    target_id,
                    target_col,
                    keys,
                    policy,
                }) => {
                    if probe.stack.len() >= 8 {
                        probe.phase = Some(PairProbePhase::Unwind { current: None });
                        continue;
                    }
                    let key_rows = ryo_table::RowCount::from(keys.len());
                    let Some(target) = keyed::pair_probe_target(
                        run.program,
                        run.buffers,
                        &run.inputs.phase(),
                        target_id,
                        target_col,
                        key_rows,
                    )?
                    else {
                        if let Some(entry) =
                            crate::kernels::concepts::subgraph::service::lookup_partition_subgraph_entry(
                                run.program,
                                run.buffers,
                                &run.inputs.phase(),
                                target_id,
                                target_col,
                                key_rows,
                            )
                        {
                            let sub = SubgraphDescent {
                                target_id,
                                target_col,
                                keys,
                                policy,
                            };
                            if let Some(missing) =
                                self.descend_partition_subgraph(run, probe, sub, entry)?
                            {
                                return Ok(PairProbeOutcome::NeedNode(missing));
                            }
                            continue;
                        }
                        probe.phase = Some(PairProbePhase::Unwind { current: None });
                        continue;
                    };
                    let descent = PairDescent {
                        target_id: target.id,
                        target_node: target.node,
                        target_col,
                        keys,
                        policy,
                    };
                    let suspended = match target.form {
                        Form::Anti(anti_args) => {
                            self.descend_pair_anti(run, probe, descent, anti_args)?
                        }
                        Form::Select(sel_key) => {
                            self.descend_pair_select(run, probe, descent, sel_key)?
                        }
                        Form::Union(_) => {
                            probe.phase = Some(PairProbePhase::Unwind { current: None });
                            None
                        }
                    };
                    if let Some(missing) = suspended {
                        return Ok(PairProbeOutcome::NeedNode(missing));
                    }
                }
                Some(PairProbePhase::RunSubgraph {
                    target_id,
                    subgraph_nodes,
                }) => {
                    let owned = match run.buffers.table(target_id) {
                        NodeTable::Materialized(tbl) => Some(tbl),
                        NodeTable::Empty => {
                            let target_node = bound_node(run.program, target_id)?;
                            Some(keyed::empty_table_of(
                                run.buffers,
                                target_id,
                                &target_node.shape,
                            )?)
                        }
                        NodeTable::Absent => None,
                    };
                    WorkerMemo::clear_temporary_subgraph(run.buffers, subgraph_nodes);
                    probe.phase = Some(PairProbePhase::Unwind { current: owned });
                }
                Some(PairProbePhase::Unwind { current }) => {
                    if let Some(outcome) = self.unwind_one_pair_frame(run, probe, current)? {
                        return Ok(outcome);
                    }
                }
                None => return Ok(PairProbeOutcome::Fallback),
            }
        }
    }

    /// Attempt or resume keyed restriction of a derived partner node for a two-source `Select`.
    #[cold]
    #[inline(never)]
    fn try_select_pair_probe<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        kept_ord: SourceOrdinal,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        if let Some(probe) = state.pair_probe.as_deref_mut() {
            let outcome = self.advance_pair_probe(run, probe)?;
            if !matches!(outcome, PairProbeOutcome::NeedNode(_)) {
                state.pair_probe = None;
            }
            return Ok(outcome);
        }
        let Some(crate::prepare::types::Producer::Node(partner_id)) =
            node.producers.get(usize::from(partner))
        else {
            return Ok(PairProbeOutcome::Fallback);
        };
        if !matches!(
            run.buffers.rows(*partner_id),
            crate::run::types::NodeRows::Absent
        ) {
            return Ok(PairProbeOutcome::Fallback);
        }
        let Some(eq_cols) = keyed::pair_equijoin_columns(select, partner, &node.source_shapes)
        else {
            return Ok(PairProbeOutcome::Fallback);
        };
        let Some(kept_table) =
            keyed::primary_table(run.buffers, node, kept_ord, &run.frame_slots[0])
        else {
            return Ok(PairProbeOutcome::Fallback);
        };
        let kept_rows = run.buffers.as_ref().store.read(kept_table).rows();
        if self.pair_probe_eligibility(
            run.program,
            run.buffers,
            &run.inputs.phase(),
            *partner_id,
            eq_cols.partner,
            kept_rows,
        )? != crate::kernels::concepts::keyed::schema::ProbeEligibility::Eligible
        {
            return Ok(PairProbeOutcome::Fallback);
        }
        let keys = run
            .buffers
            .as_ref()
            .store
            .each_key(kept_table, eq_cols.kept);
        let probe = state.pair_probe.insert(Box::new(PairProbeState {
            phase: Some(PairProbePhase::Descend {
                target_id: *partner_id,
                target_col: eq_cols.partner,
                keys,
                policy: NullKeyPolicy::SkipNull,
            }),
            stack: Vec::new(),
        }));
        let outcome = self.advance_pair_probe(run, probe)?;
        if !matches!(outcome, PairProbeOutcome::NeedNode(_)) {
            state.pair_probe = None;
        }
        Ok(outcome)
    }

    /// Resolve the non-native pair partner reader via bucket scan, heavy partition probe, or pull.
    fn resolve_pair_partner<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        kept: &Store::Reader<'r>,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairPartner<'r, Store>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        use crate::run::concepts::native_keyed::service::NativePartner;
        let kept_ord = select_order::kept_ordinal(partner);
        let owner = run.node;
        let condition = operators::select::item::condition(select);
        let partner_slot = &run.frame_slots[1];
        let native = if state.pair_probe.is_none() {
            crate::run::concepts::native_keyed::service::partner(
                run,
                condition,
                partner,
                kept,
                partner_slot,
            )?
        } else {
            NativePartner::Declined
        };
        match native {
            NativePartner::Matched(reader) => {
                return Ok(PairPartner::Ready {
                    reader,
                    bucket: None,
                });
            }
            NativePartner::Empty => {
                run.output = NodeTable::Empty;
                return Ok(PairPartner::Suspend(KernelProgress::Done));
            }
            NativePartner::Declined => {}
        }
        let bucket = if state.pair_probe.is_none() {
            self.select_bucket(run, partner, condition, partner_slot)?
        } else {
            BucketedScan::Declined
        };
        match bucket {
            BucketedScan::Matched(bucketed) => {
                return Ok(PairPartner::Ready {
                    reader: bucketed.reader,
                    bucket: Some(bucketed.column),
                });
            }
            BucketedScan::Empty => {
                run.output = NodeTable::Empty;
                return Ok(PairPartner::Suspend(KernelProgress::Done));
            }
            BucketedScan::Declined => {}
        }
        let probe_candidate = state.pair_probe.is_some()
            || matches!(
                node.producers.get(usize::from(partner)),
                Some(crate::prepare::types::Producer::Node(partner_id))
                    if run
                        .program
                        .as_ref()
                        .nodes
                        .get(crate::prepare::concepts::demands::service::plan_index(*partner_id).0)
                        .is_some_and(|target| {
                            target.profile.probe_reachable
                                == crate::prepare::types::ProbeReachability::HeavyPartition
                        })
            );
        let outcome = if probe_candidate {
            self.try_select_pair_probe(run, node, select, partner, kept_ord, state)?
        } else {
            PairProbeOutcome::Fallback
        };
        match outcome {
            PairProbeOutcome::NeedNode(id) => {
                Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)))
            }
            PairProbeOutcome::Restricted(restricted) => {
                let table = partner_slot.get_or_init(|| restricted);
                run.buffers.as_mut().temporaries.push(table.clone());
                Ok(PairPartner::Ready {
                    reader: run.buffers.as_ref().store.read(table),
                    bucket: None,
                })
            }
            PairProbeOutcome::Fallback => {
                if let Some(id) = execute::missing_node(run, owner, partner)? {
                    return Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)));
                }
                Ok(PairPartner::Ready {
                    reader: self.pull_ready(run, owner, partner, partner_slot)?,
                    bucket: None,
                })
            }
        }
    }

    /// Advance a two-source `Call::Select` with native keyed and bucket-scan shortcuts.
    fn step_select_pair<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        node: &'r BoundNode,
        select: &Selection,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let owner = run.node;
        let condition = operators::select::item::condition(select);
        let partner = select_order::choose_pair_partner(
            run.program,
            node,
            run.buffers,
            condition,
            &args.probe,
        );
        let kept_ord = select_order::kept_ordinal(partner);
        if run.primary_reader.is_none() {
            match self.select_bucket(run, kept_ord, condition, &run.frame_slots[0])? {
                BucketedScan::Matched(bucketed) => {
                    run.primary_reader = Some(bucketed.reader);
                    state.primary_counted = PrimaryCount::Counted;
                    state.primary_bucket = Some(bucketed.column);
                }
                BucketedScan::Empty => {
                    run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {}
            }
        }
        if let Some(done) = self.ensure_nonempty_primary(run, owner, kept_ord, state)? {
            return Ok(done);
        }
        let kept = execute::take_primary(run)?;
        let (matched, partner_bucket) =
            match self.resolve_pair_partner(run, node, select, partner, &kept, state)? {
                PairPartner::Ready { reader, bucket } => (reader, bucket),
                PairPartner::Suspend(KernelProgress::NeedNode(id)) => {
                    run.primary_reader = Some(kept);
                    return Ok(KernelProgress::NeedNode(id));
                }
                PairPartner::Suspend(other) => return Ok(other),
            };
        if usize::from(matched.rows()) == 0 {
            run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let sources = select_order::order_pair_readers(partner, kept, matched);
        let bucketed =
            select_order::order_pair_readers(partner, state.primary_bucket, partner_bucket);
        let reaches = if matches!(
            run.inputs.phase(),
            crate::run::types::RunPhase::AfterLastFile(_)
        ) {
            let source_tables = select_order::order_pair_readers(
                partner,
                run.frame_slots[0].get(),
                run.frame_slots[1].get(),
            );
            select_candidate_reaches(
                &run.buffers.as_ref().store,
                &select.candidates,
                &source_tables,
            )
        } else {
            [ryo_table::KeyReach::EveryPiece; 2]
        };
        self.finish_select_readers(run, select, args, &sources, bucketed, reaches)
    }

    /// Advance `Call::Select` (seeded closure, paired probe, or general multi-source).
    fn step_select<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        node: &'r BoundNode,
        step: &StepRecipe,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let owner = run.node;
        let BoundOperation::Select(select) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        if let Some(target) =
            select_kernel::seeded_target(run.program, run.buffers, node, select, args)
        {
            if let Some(done) = self.ensure_nonempty_primary(run, owner, 0.into(), state)? {
                return Ok(done);
            }
            if let Some(id) = execute::missing_node(run, target.closure_id, 0.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let driving = execute::take_primary(run)?;
            let e_slot = OnceCell::new();
            let edges = self.pull_ready(run, target.closure_id, 0.into(), &e_slot)?;
            let start = self
                .functions
                .instruments()
                .enter(crate::kernels::constants::ADJACENCY.into());
            let dest = select_kernel::index_seeded::<Store>(
                &mut run.buffers.as_mut().graph,
                &target,
                &edges,
            );
            self.functions.instruments().leave(start, &[]);
            select_kernel::finish_seeded_table(run, &target, &driving, &dest?)?;
            return Ok(KernelProgress::Done);
        }
        if node.source_shapes.len() == 2 {
            return self.step_select_pair(run, node, select, args, state);
        }
        if node.source_shapes.len() == 1 {
            let slot = OnceCell::new();
            let (source, bucket_col) = match self.select_bucket(
                run,
                0.into(),
                operators::select::item::condition(select),
                &slot,
            )? {
                BucketedScan::Matched(bucketed) => (bucketed.reader, Some(bucketed.column)),
                BucketedScan::Empty => {
                    run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {
                    if let Some(id) = execute::missing_node(run, owner, 0.into())? {
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    (self.pull_ready(run, owner, 0.into(), &slot)?, None)
                }
            };
            if usize::from(source.rows()) == 0 {
                run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            let reaches = if matches!(
                run.inputs.phase(),
                crate::run::types::RunPhase::AfterLastFile(_)
            ) {
                select_candidate_reaches(
                    &run.buffers.as_ref().store,
                    &select.candidates,
                    &[slot.get(), None],
                )
            } else {
                [ryo_table::KeyReach::EveryPiece; 2]
            };
            return self.finish_select_readers(
                run,
                select,
                args,
                &[source],
                [bucket_col, None],
                reaches,
            );
        }
        let count = node.source_shapes.len();
        if let Some(id) =
            execute::first_missing_node(run, owner, (0..count).map(SourceOrdinal::from))?
        {
            return Ok(KernelProgress::NeedNode(id));
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(count)
            .collect::<Vec<_>>();
        let sources = self.pull_all(run, owner, &handles)?;
        self.finish_select_readers(
            run,
            select,
            args,
            &sources,
            [None, None],
            [ryo_table::KeyReach::EveryPiece; 2],
        )
    }

    /// Execute one probe step of `step_antijoin`, returning `Some(NeedNode)` if suspended.
    fn probe_one_anti<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        cur_owner: PlanNodeId,
        cur_args: &'r AntijoinArguments,
        left_table: &Store::Table,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let active = state
            .anti_stack
            .last()
            .map_or(left_table, |frame| &frame.left);
        let Some(ProbeTarget {
            id,
            node,
            form,
            column,
            keys,
        }) = keyed::probe_target(
            run.program,
            run.buffers,
            &run.inputs.phase(),
            cur_owner,
            cur_args,
            active,
        )?
        else {
            state.anti_phase = Some(AntiPhase::Unwind { current: None });
            return Ok(None);
        };
        let next_phase = match form {
            Form::Union(mapping) => {
                if let Some(missing) = execute::first_missing_node(run, id, [0.into(), 1.into()])? {
                    return Ok(Some(missing));
                }
                let (l_slot, r_slot) = (OnceCell::new(), OnceCell::new());
                let lhs = self.pull_ready(run, id, 0.into(), &l_slot)?;
                let rhs = self.pull_ready(run, id, 1.into(), &r_slot)?;
                let rt = RestrictedTarget {
                    id,
                    node,
                    column,
                    keys,
                };
                self.apply_union_probe(run.buffers, rt, mapping, &lhs, &rhs)?
            }
            Form::Select(selection_key) => {
                let count = node.producers.len();
                if let Some(missing) =
                    execute::first_missing_node(run, id, (0..count).map(SourceOrdinal::from))?
                {
                    return Ok(Some(missing));
                }
                let handles = std::iter::repeat_with(OnceCell::new)
                    .take(count)
                    .collect::<Vec<_>>();
                let readers = self.pull_all(run, id, &handles)?;
                let probe = SelectProbe {
                    id,
                    node,
                    selection_key,
                    keys,
                };
                let ans = self.finish_restricted_select(run, probe, &readers, &handles)?;
                if ans.is_some() {
                    WorkerMemo::counted(run.buffers, id);
                }
                AntiPhase::Unwind { current: ans }
            }
            Form::Anti(inner_args) => {
                if let Some(missing) = execute::missing_node(run, id, 0.into())? {
                    return Ok(Some(missing));
                }
                let whole_slot = OnceCell::new();
                let whole = self.pull_ready(run, id, 0.into(), &whole_slot)?;
                let rt = RestrictedTarget {
                    id,
                    node,
                    column,
                    keys,
                };
                keyed::apply_anti_probe(run.buffers, rt, inner_args, &whole, &mut state.anti_stack)?
            }
        };
        state.anti_phase = Some(next_phase);
        Ok(None)
    }

    /// Advance `Call::Antijoin` including iterative keyed right-producer probing and unwind.
    fn step_antijoin<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        node: &BoundNode,
        args: &'r AntijoinArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let owner = run.node;
        if let Some(done) = self.ensure_nonempty_primary(run, owner, 0.into(), state)? {
            return Ok(done);
        }
        if state.probe_span.is_none() {
            state.probe_span = Some(
                self.functions
                    .instruments()
                    .enter(crate::kernels::constants::ANTI_PROBE.into()),
            );
            state.anti_phase = Some(AntiPhase::Probe { owner, args });
        }
        let Some(left_table) = run.frame_slots[0].get() else {
            return Err(OperatorFault::NotRun);
        };
        loop {
            match state.anti_phase.take() {
                Some(AntiPhase::Probe {
                    owner: cur_owner,
                    args: cur_args,
                }) => {
                    if let Some(id) =
                        self.probe_one_anti(run, cur_owner, cur_args, left_table, state)?
                    {
                        state.anti_phase = Some(AntiPhase::Probe {
                            owner: cur_owner,
                            args: cur_args,
                        });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                }
                Some(AntiPhase::Unwind { mut current }) => {
                    if let Some(frame_id) = state.anti_stack.last().map(|frame| frame.id) {
                        if current.is_none()
                            && let Some(id) = execute::missing_node(run, frame_id, 1.into())?
                        {
                            state.anti_phase = Some(AntiPhase::Unwind { current });
                            return Ok(KernelProgress::NeedNode(id));
                        }
                        let slot = OnceCell::new();
                        let fallback = if current.is_none() {
                            Some(self.pull_ready(run, frame_id, 1.into(), &slot)?)
                        } else {
                            None
                        };
                        let Some(frame) = state.anti_stack.pop() else {
                            return Err(OperatorFault::NotRun);
                        };
                        current = Some(self.unwind_anti_frame(
                            run.buffers,
                            frame,
                            current,
                            fallback.as_ref(),
                        )?);
                        state.anti_phase = Some(AntiPhase::Unwind { current });
                        continue;
                    }
                    if let Some(owned) = current {
                        self.leave_probe(state);
                        let left = execute::take_primary(run)?;
                        self.finish_anti_owned(run, node, args, &left, owned)?;
                        return Ok(KernelProgress::Done);
                    }
                    if let Some(id) = execute::missing_node(run, owner, 1.into())? {
                        state.anti_phase = Some(AntiPhase::Unwind { current: None });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    let slot = OnceCell::new();
                    let right = self.pull_ready(run, owner, 1.into(), &slot)?;
                    self.leave_probe(state);
                    let left = execute::take_primary(run)?;
                    self.finish_antijoin(run, node, args, &left, &right, slot.get())?;
                    return Ok(KernelProgress::Done);
                }
                None => return Err(OperatorFault::NotRun),
            }
        }
    }

    /// Advance an N-ary `Call::Union` over two or more inputs in a single deduplicating pass.
    fn step_union<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        node: &BoundNode,
        step: &StepRecipe,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let owner = run.node;
        let count = node.producers.len();
        if count == 2 {
            if let Some(id) = self.ensure_primary(run, owner, 0.into(), state)? {
                return Ok(KernelProgress::NeedNode(id));
            }
            if let Some(id) = execute::missing_node(run, owner, 1.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let left = execute::take_primary(run)?;
            let right = self.pull_ready(run, owner, 1.into(), &run.frame_slots[1])?;
            let mut non_empty = Vec::with_capacity(2);
            if usize::from(left.rows()) > 0 {
                non_empty.push(operators::union::types::UnionSource {
                    input: 0.into(),
                    reader: left,
                });
            }
            if usize::from(right.rows()) > 0 {
                non_empty.push(operators::union::types::UnionSource {
                    input: 1.into(),
                    reader: right,
                });
            }
            if non_empty.is_empty() {
                run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            self.union_many(run, node, step, &non_empty)?;
            return Ok(KernelProgress::Done);
        }
        for ord in state.union_next..count {
            if let Some(id) = execute::missing_node(run, owner, ord.into())? {
                state.union_next = ord;
                return Ok(KernelProgress::NeedNode(id));
            }
        }
        state.union_next = count;
        let mut active_ords = Vec::new();
        for ord in 0..count {
            if let Some(crate::prepare::types::Producer::Node(id)) = node.producers.get(ord)
                && matches!(
                    crate::run::concepts::inputs::service::stored(run.buffers, *id),
                    NodeTable::Empty
                )
            {
                continue;
            }
            active_ords.push(ord);
        }
        if active_ords.is_empty() {
            run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(active_ords.len())
            .collect::<Vec<_>>();
        let mut non_empty = Vec::with_capacity(active_ords.len());
        for (&ord, slot) in active_ords.iter().zip(&handles) {
            let reader = self.pull_ready(run, owner, ord.into(), slot)?;
            if usize::from(reader.rows()) > 0 {
                non_empty.push(operators::union::types::UnionSource {
                    input: ord.into(),
                    reader,
                });
            }
        }
        if non_empty.is_empty() {
            run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        self.union_many(run, node, step, &non_empty)?;
        Ok(KernelProgress::Done)
    }

    /// Advance one non-recursive step of kernel execution, returning `NeedNode` when an upstream run is needed.
    fn step_kernel<'r, D, Store, P, R>(
        &self,
        run: &mut Evaluation<'r, D, Store, P, R>,
        node: &'r BoundNode,
        step: &StepRecipe,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Sel: SelectExecution,
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        let owner = run.node;
        match execute::classify(&node.call) {
            KernelDispatch::Base => {
                if let Some(id) = execute::missing_node(run, owner, 0.into())? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let mark = run.buffers.as_ref().temporaries.len().into();
                let slot = OnceCell::new();
                let rows = self.pull_ready(run, owner, 0.into(), &slot)?.rows();
                let temporaries = run.buffers.as_ref().temporaries.len().into();
                self.finish_base(slot, rows, mark, temporaries, |table| {
                    use operators::base::types::BaseTable;
                    match table {
                        BaseTable::Promote(result) => {
                            drop(run.buffers.as_mut().temporaries.pop());
                            Publication::publish(run, result);
                        }
                        BaseTable::Lend(result) => {
                            run.output = NodeTable::Materialized(
                                crate::run::types::TableHandle::Lent(result),
                            );
                        }
                        BaseTable::Empty => {
                            run.output = NodeTable::Empty;
                        }
                    }
                })?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Paired => {
                let first = self.choose_paired_first(run.program, node, run.buffers);
                let second = select_order::kept_ordinal(first);
                if let Some(done) = self.ensure_nonempty_primary(run, owner, first, state)? {
                    return Ok(done);
                }
                if let Some(id) = execute::missing_node(run, owner, second)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let first_reader = execute::take_primary(run)?;
                let second_reader = self.pull_ready(run, owner, second, &run.frame_slots[1])?;
                if usize::from(second_reader.rows()) == 0 {
                    run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                let [left, right] =
                    select_order::order_pair_readers(second, first_reader, second_reader);
                self.run_paired(run, node, &left, &right)?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Select(args) => self.step_select(run, node, step, args, state),
            KernelDispatch::Antijoin(args) => self.step_antijoin(run, node, args, state),
            KernelDispatch::RenderSyntax(args) => {
                if let Some(id) = self.ensure_primary(run, owner, 0.into(), state)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let source = execute::take_primary(run)?;
                let start = self
                    .functions
                    .instruments()
                    .enter(crate::kernels::constants::RENDER.into());
                let answer = self.run_render(run, node, args, &source);
                self.functions.instruments().leave(start, &[]);
                answer?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Union => self.step_union(run, node, step, state),
            KernelDispatch::Standard => {
                if let Some(prim) = execute::primary_ordinal(&node.call)?
                    && let Some(id) = self.ensure_primary(run, owner, prim, state)?
                {
                    return Ok(KernelProgress::NeedNode(id));
                }
                if let Some(id) =
                    execute::missing_standard_node(run, node, run.primary_reader.as_ref())?
                {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let primary = std::mem::take(&mut run.primary_reader);
                let slots = [const { OnceCell::new() }; 3];
                let mut extras: [Option<Store::Reader<'_>>; 3] = [None, None, None];
                while let Some(req) = execute::next_pull(run, node, primary.as_ref(), &extras)? {
                    if req.kind == PullKind::Standard {
                        if let Some(id) = execute::missing_node(run, owner, req.ordinal)? {
                            run.primary_reader = primary;
                            return Ok(KernelProgress::NeedNode(id));
                        }
                        let slot = execute::next_extra_slot(&slots, &extras)?;
                        let reader = self.pull_ready(run, owner, req.ordinal, slot)?;
                        execute::push_extra(&mut extras, reader)?;
                    }
                }
                self.run_standard(run, node, step, primary.as_ref(), extras)?;
                Ok(KernelProgress::Done)
            }
        }
    }

    /// Release pending antijoin resources and close any open probe span on error.
    fn abort_kernel<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        mut state: KernelState<'_, Store, I::Start>,
    ) where
        Store: Tables,
    {
        if let Some(AntiPhase::Unwind {
            current: Some(owned),
        }) = state.anti_phase.take()
        {
            run.buffers.as_mut().store.release(owned);
        }
        keyed::release_pending(run.buffers, std::mem::take(&mut state.anti_stack));
        if let Some(mut probe) = state.pair_probe.take() {
            match probe.phase.take() {
                Some(PairProbePhase::Unwind {
                    current: Some(owned),
                }) => {
                    run.buffers.as_mut().store.release(owned);
                }
                Some(PairProbePhase::RunSubgraph { subgraph_nodes, .. }) => {
                    WorkerMemo::clear_temporary_subgraph(run.buffers, subgraph_nodes);
                }
                Some(PairProbePhase::Descend { .. } | PairProbePhase::Unwind { current: None })
                | None => {}
            }
            keyed::release_pending_pairs(run.buffers, std::mem::take(&mut probe.stack));
        }
        self.leave_probe(&mut state);
    }
}

impl<C, I, Sel, Ops, Fns> KernelsService<C, I, Sel, Ops, Fns> {
    /// Replace precisely one operator's preparation and execution.
    pub fn with<X>(self, name: OperatorName, replacement: X) -> Swapped<Self, X>
    where
        X: KernelPrepare,
    {
        ::core::convert::From::from(Replacements {
            primary: self,
            name,
            replacement,
        })
    }
}

impl<
    Store: Tables,
    C: Compare + Clone + Send + Sync,
    I: Instruments,
    Sel: SelectExecution + Clone + Send + Sync,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelection<ScalarFunctions<I, Fns>> + Clone + Send + Sync,
> Kernels<Store> for KernelsService<C, I, Sel, Ops, Fns>
{
    fn kernel<N, T, M, P, R>(
        &self,
        step: &PreparedStep,
        run: &mut KernelRun<'_, RunService<N, T, M>, Store, P, R>,
    ) -> Result<(), OperatorFault>
    where
        N: Kernels<Store>,
        T: Stops<Store>,
        M: Instruments,
        P: PlanInputs<Store>,
        R: Resources<Instruments = P::Instruments>,
    {
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::kernel)).into(),
            || {
                let run = run.as_mut();
                let node = check_step_ready(run.program, run.buffers, run.node, step)?;
                let mut state = KernelState {
                    primary_counted: PrimaryCount::Pending,
                    primary_bucket: None,
                    probe_span: None,
                    anti_phase: None,
                    union_next: 0,
                    anti_stack: Vec::new(),
                    pair_probe: None,
                };
                loop {
                    match self.step_kernel(run, node, step.as_ref(), &mut state) {
                        Ok(KernelProgress::Done) => return Ok(()),
                        Ok(KernelProgress::NeedNode(producer)) => {
                            if let Err(fault) = run.driver.run(
                                run.program,
                                producer,
                                run.buffers,
                                run.inputs,
                                run.resources,
                            ) {
                                self.abort_kernel(run, state);
                                return Err(fault);
                            }
                        }
                        Err(fault) => {
                            self.abort_kernel(run, state);
                            return Err(fault);
                        }
                    }
                }
            },
        )
    }
}

/// Chain a second replacement without erasing the nested types.
pub fn with<K, X, Y>(
    primary: Swapped<K, X>,
    name: OperatorName,
    replacement: Y,
) -> Swapped<Swapped<K, X>, Y>
where
    Y: KernelPrepare,
{
    ::core::convert::From::from(Replacements {
        primary,
        name,
        replacement,
    })
}

use crate::operator_catalog::collections::operators::ordered_match::types::OrderedKey;
use crate::operator_catalog::concepts::columns::interface::FilteredRows;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMerge;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
impl<C, I, Sel, Ops, Fns> FilteredRows for KernelsService<C, I, Sel, Ops, Fns>
where
    Self: OperationInstruments,
{
    fn copy_matching(
        &self,
        source: &impl ryo_table::StoredRead,
        columns: &[impl ColumnRead],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
        mut keep: impl FnMut(RowNumber) -> RowHit,
    ) -> Result<(), OperatorFault> {
        self.operation_observer().measure_result(
            crate::operator_catalog::constants::COPY_MATCHING_POINT.into(),
            || {
                for row in source.rows().row_numbers()? {
                    if keep(row) == RowHit::Hit {
                        writer.selected(source, columns, row);
                    }
                }
                Ok(())
            },
        )
    }
}

impl<C, I, Sel, Ops, Fns> OrderedMerge for KernelsService<C, I, Sel, Ops, Fns>
where
    Self: OperationInstruments,
{
    fn merge_keys<K>(
        &self,
        left: &[OrderedKey<K>],
        right: &[OrderedKey<K>],
        mut emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        K: Ord,
    {
        let point = crate::operator_catalog::constants::MERGE_KEYS_POINT;
        self.operation_observer().measure_result(point.into(), || {
            for side in [right, left] {
                if side.array_windows::<2>().any(|[first, second]| {
                    first.key == second.key && first.point.0 == second.point.0
                }) {
                    return Err(OperatorFault::DuplicateOrder);
                }
            }
            let mut remaining = right.iter().peekable();
            for entry in left {
                while remaining
                    .next_if(|candidate| {
                        candidate.key < entry.key
                            || (candidate.key == entry.key && candidate.point.0 <= entry.point.0)
                    })
                    .is_some()
                {}
                if let Some(matched) = remaining.next_if(|candidate| candidate.key == entry.key) {
                    emit(entry.point.1, matched.point.1);
                }
            }
            Ok(())
        })
    }
}

use crate::operator_catalog::concepts::ordered_match_keys::schema::BoundOrdering;
use crate::operator_catalog::concepts::semantic_ordering::interface::{
    KeyOrdering, SemanticOrdering,
};
impl<C, I, Sel, Ops, Fns> SemanticOrdering for KernelsService<C, I, Sel, Ops, Fns> {
    fn bind_ordering<'a>(
        &self,
        symbols: &'a impl ryo_symbols::Lookup,
        kinds: &'a [ryo_table::CellKind],
    ) -> impl KeyOrdering + 'a {
        BoundOrdering { symbols, kinds }
    }
}
