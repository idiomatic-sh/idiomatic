// ignore: idiomatic.arch/file-length - KernelsService owns all inherent &self methods using its injected compare and instruments collaborators in one module (clippy::multiple_inherent_impl forbids splitting inherent impls across files)
//! Invoke the selected operator implementation over bound schemas and worker tables.
use crate::compare::collections::functions::interface::FunctionOperation;
use crate::compare::concepts::binding::interface::ScalarWords;
use crate::compare::interface::Compare;
use crate::compare::schema::ScalarCell;
use crate::compare::service::{
    compare, compare_cells, make_text, matched, read_row_cell, scalar_function, spelling,
    spelling_id, test_scalar, verdict,
};
use crate::compare::types::{Function, Membership, PredicateOutcome, Scalar};
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::concepts::execute::schema::{
    AntiPhase, KernelDispatch, KernelProgress, KernelState, PairProbeState, PrimaryCount,
    PrimaryOwnership, PullKind,
};
use crate::kernels::concepts::execute::service::{self as execute, check_step_ready};
use crate::kernels::concepts::keyed::schema::{
    Form, NullKeyPolicy, PairProbePhase, PendingPairFrame, ProbeTarget, RestrictedTarget,
    SelectProbe,
};
use crate::kernels::concepts::keyed::service as keyed;
use crate::kernels::concepts::ordered_sets::service as sets;
use crate::kernels::concepts::recipe::types::{BoundOperation, PreparedStep, StepRecipe};
use crate::kernels::concepts::select::service as select_kernel;
use crate::kernels::concepts::select_order::service as select_order;
use crate::kernels::concepts::select_plan::schema::{
    ALL_COLUMNS_MASK, ColumnMask, CompiledSelectPlan,
};
use crate::kernels::concepts::select_plan::service as select_plan;
use crate::kernels::concepts::unary::service as unary;
use crate::kernels::interface::Kernels;
use crate::kernels::types::{Evaluation, KernelRun, Replacements, Swapped};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::select::types::{SelectArguments, Selection};
use crate::operator_catalog::concepts::arguments::types::ProbeMark;
use crate::operator_catalog::concepts::columns::interface::RowWrite as _;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::concepts::select_execution::service::{
    next_candidate, open_candidates_with_reach,
};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::BoundNode;
use crate::run::concepts::evaluate::service::{bound_node, cached_recipe, store_recipe};
use crate::run::concepts::inputs::service::{
    ResolvedInput, count_input, fill_and_read_fact, open_node_input, read_filled_fact,
    resolve_input,
};
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::schema::LazyWriter;
use crate::run::concepts::writers::service::{
    finish_lazy, finish_lazy_table, lazy_writer_from, open_lazy,
};
use crate::run::interface::{PlanInputs, Run as _};
use crate::run::service::{RunService, publish_optional};
use crate::run::types::NodeTable;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_table::{ColumnRead, RowHit, RowNumber, StoredRead as _, TableRead, Tables};
use std::cell::OnceCell;

/// Concrete kernel set shared by all nodes of one graph.
#[derive(Clone, Debug)]
pub struct KernelsService<C, I> {
    /// Scalar evaluation supplied by the composition root.
    compare: C,
    /// Observer supplied by the composition root.
    instruments: I,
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
        /// Whether the partner table was created solely for this step (native/bucket/restricted).
        ownership: PrimaryOwnership,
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
    /// Whether each input source is single-use or potentially shared across consumers.
    sharing: [crate::kernels::concepts::band::schema::SourceSharing; 2],
    /// Optional worker-cached compiled `Select` plan for zero-allocation execution.
    plan: Option<&'a CompiledSelectPlan>,
}

/// Bundled reader metadata passed to [`KernelsService::finish_select_readers`].
#[derive(Clone, Copy)]
struct SelectReaderMeta<'a> {
    /// Logical column already bucket-filtered by `select_bucket` for each source, if any.
    bucketed: [Option<ryo_table::ColumnNumber>; 2],
    /// Piece-routing reach for each candidate key column (`EveryPiece` on single-file).
    reaches: [ryo_table::KeyReach; 2],
    /// Whether each input source is single-use or potentially shared across consumers.
    sharing: [crate::kernels::concepts::band::schema::SourceSharing; 2],
    /// Optional worker-cached compiled `Select` plan for zero-allocation execution.
    plan: Option<&'a CompiledSelectPlan>,
}

/// Determine whether input `ordinal` of `node` is consumed solely by this step or may be shared.
fn source_sharing_of<Store>(
    program: &crate::prepare::types::PreparedProgram,
    buffers: &crate::run::types::FileBuffers<Store>,
    node: &BoundNode,
    ordinal: SourceOrdinal,
    ownership: PrimaryOwnership,
) -> crate::kernels::concepts::band::schema::SourceSharing
where
    Store: Tables,
{
    use crate::kernels::concepts::band::schema::SourceSharing;
    if ownership == PrimaryOwnership::Ephemeral {
        return SourceSharing::SingleUse;
    }
    if let Some(crate::prepare::types::Producer::Node(up_id)) =
        node.producers.get(usize::from(ordinal))
        && !buffers.as_ref().protected.contains(up_id)
        && program
            .as_ref()
            .nodes
            .get(crate::prepare::concepts::demands::service::plan_index(*up_id).0)
            .is_some_and(|up| up.consumers == crate::prepare::types::Consumers::Single)
    {
        return SourceSharing::SingleUse;
    }
    SourceSharing::Shared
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
    /// Compiled residual predicate checks (stack-inline for `<= 8` checks).
    checks: crate::kernels::concepts::flat_eval::schema::FlatChecks<'a, C>,
}

/// Cell-reading view over stack-inline `&[&[Col]]` or multi-source `&[Vec<Col>]` cursors.
#[derive(Clone, Copy)]
enum CursorSlices<'a, Col> {
    /// Stack-inline cursor slices for 1..=2 select inputs.
    Inline(&'a [&'a [Col]]),
    /// Heap-owned per-source cursor vectors for 3+ select inputs.
    Owned(&'a [Vec<Col>]),
}

impl<Col> CursorSlices<'_, Col>
where
    Col: ColumnRead,
{
    /// Read `(source, column)` at `rows[source]`.
    #[inline]
    fn cell(
        self,
        rows: &[RowNumber],
        source: SourceOrdinal,
        column: ryo_table::ColumnNumber,
    ) -> Result<ryo_table::CellWord, OperatorFault> {
        match self {
            Self::Inline(slices) => crate::kernels::concepts::flat_eval::service::read_table_cell(
                slices, rows, source, column,
            ),
            Self::Owned(vecs) => read_row_cell(vecs, rows, source, column),
        }
    }
}

/// Borrow cached active dedup column ordinals for `phase`, when a compiled plan exists.
#[inline]
fn cached_dedup_cols(
    plan: Option<&CompiledSelectPlan>,
    phase: crate::kernels::concepts::band::schema::PairPhase,
) -> Option<&[ryo_table::ColumnNumber]> {
    plan.map(|compiled| {
        if phase == crate::kernels::concepts::band::schema::PairPhase::SingleFileClean {
            compiled.dedup_clean.as_ref()
        } else {
            compiled.dedup_general.as_ref()
        }
    })
}

/// Convert a `Count` row index to `RowNumber`, faulting on `u32` overflow.
#[inline]
fn row_number_of(index: ryo_table::Count) -> Result<RowNumber, OperatorFault> {
    u32::try_from(usize::from(index))
        .map(RowNumber::from)
        .map_err(|_overflow| OperatorFault::ShapeMismatch)
}

/// Resolve active dedup columns from `plan`, lazily collecting into `fallback` otherwise.
fn resolve_dedup_slice<'a>(
    plan: Option<&'a CompiledSelectPlan>,
    phase: crate::kernels::concepts::band::schema::PairPhase,
    fallback: &'a mut Option<ActiveDedupCols>,
    values: &[Scalar],
) -> &'a [ryo_table::ColumnNumber] {
    cached_dedup_cols(plan, phase).unwrap_or_else(|| {
        fallback
            .get_or_insert_with(|| ActiveDedupCols::collect(values, phase))
            .as_slice()
    })
}

/// Open candidate scan state for `run_select_general_cols`.
fn open_select_scan<'a, S>(
    candidates: &'a operators::select::types::Candidates,
    spec: SelectSpec<'_>,
    inputs: &'a [S],
) -> Result<
    crate::operator_catalog::concepts::select_execution::service::CandidateScan<'a, S>,
    OperatorFault,
>
where
    S: TableRead,
{
    open_candidates_with_reach(
        candidates,
        &spec.args.probe,
        inputs,
        spec.reaches,
        spec.phase,
        spec.sharing,
    )
}

/// Bind precompiled projections when `plan` is available, or compile from `values` otherwise.
fn bind_or_compile_projs<'a, Col>(
    plan: Option<&CompiledSelectPlan>,
    values: &'a [Scalar],
    columns: CursorSlices<'a, Col>,
) -> crate::kernels::concepts::flat_eval::schema::FlatProjs<'a, Col>
where
    Col: ColumnRead,
{
    use crate::kernels::concepts::flat_eval::{
        schema::FlatProjs,
        service::{bind_projections, compile_projections},
    };
    match (plan, columns) {
        (Some(compiled), CursorSlices::Inline(slices)) => {
            bind_projections(compiled.proj_specs.as_slice(), values, slices)
        }
        (_, CursorSlices::Inline(slices)) => {
            FlatProjs::from_vec(compile_projections(values, slices))
        }
        (_, CursorSlices::Owned(vecs)) => FlatProjs::from_vec(compile_projections(values, vecs)),
    }
}

/// Return cached used-column bitmask for `ordinal`, falling back to scanning `condition`/`values`.
fn used_cols_for(
    plan: Option<&CompiledSelectPlan>,
    condition: &Scalar,
    values: &[Scalar],
    ordinal: SourceOrdinal,
) -> ColumnMask {
    plan.map_or_else(
        || select_plan::used_column_mask(condition, values, ordinal),
        |compiled| {
            compiled
                .used_cols
                .get(usize::from(ordinal))
                .copied()
                .unwrap_or(ALL_COLUMNS_MASK)
        },
    )
}

/// Pre-opened cursors, candidate scan plan, and optional projections for `run_select_general_cols`.
struct GeneralScan<'a, C> {
    /// Opened column cursors per input source.
    columns: CursorSlices<'a, C>,
    /// Candidate scan choice and compiled residual checks.
    plan: SelectScanPlan<'a, C>,
    /// Pre-bound projections when a cached `CompiledSelectPlan` was available.
    projections: Option<crate::kernels::concepts::flat_eval::schema::FlatProjs<'a, C>>,
}

/// Whether a two-source select already has an active keyed partner probe in progress.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeActive {
    /// No active probe state machine yet.
    Idle,
    /// Resuming an in-progress probe state machine.
    Active,
}

/// Whether a two-source select partner should enter `try_select_pair_probe`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeCandidate {
    /// Skip keyed partner probing and pull directly.
    Skip,
    /// Attempt keyed partner probing.
    Candidate,
}

/// Check if an evaluation partner node is eligible for `try_select_pair_probe`.
fn is_pair_probe_candidate<D, Store, P, R>(
    run: &Evaluation<'_, D, Store, P, R>,
    node: &BoundNode,
    partner: SourceOrdinal,
    active_probe: ProbeActive,
) -> ProbeCandidate
where
    Store: Tables,
    P: PlanInputs<Store>,
{
    let eligible = active_probe == ProbeActive::Active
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
                            || (matches!(run.inputs.phase(), crate::run::types::RunPhase::File(_))
                                && matches!(
                                    target.call,
                                    crate::operator_catalog::types::OperatorCall::Select(_)
                                )
                                && target.producers.len() == 2
                                && (0..2).all(|ord| {
                                    crate::run::concepts::native_keyed::service::resolve_tree_source(
                                        run.program,
                                        run.buffers,
                                        target,
                                        ord.into(),
                                    )
                                    .is_some()
                                }))
                    })
        );
    if eligible {
        ProbeCandidate::Candidate
    } else {
        ProbeCandidate::Skip
    }
}

/// Next keyed descent target produced by [`KernelsService::next_select_descent`].
struct NextDescent<K> {
    /// Downstream node ID to restrict.
    target_id: PlanNodeId,
    /// Output column on `target_id` to match against `keys`.
    target_col: ryo_table::ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    keys: K,
}

/// Bundled partner lookup inputs passed to [`KernelsService::resolve_pair_partner`].
#[derive(Clone, Copy)]
struct PartnerLookup<'a, 'r> {
    /// Bound two-source select node.
    node: &'r BoundNode,
    /// Bound selection recipe.
    select: &'a Selection,
    /// Partner input ordinal (`0` or `1`).
    partner: SourceOrdinal,
    /// Optional worker-cached compiled `Select` plan.
    plan: Option<&'a CompiledSelectPlan>,
}

/// Choose effective candidates and compile residual checks, stripping constraints already
/// guaranteed by `select_bucket` or `open_candidates`.
fn plan_select_scan<'a, C, T>(
    select: &'a Selection,
    input_count: ryo_table::Count,
    bucketed_first: Option<ryo_table::ColumnNumber>,
    columns: &'a [T],
    cached: Option<&CompiledSelectPlan>,
) -> SelectScanPlan<'a, C>
where
    C: ColumnRead,
    T: AsRef<[C]>,
{
    use crate::kernels::concepts::flat_eval::schema::FlatChecks;
    use crate::kernels::concepts::flat_eval::service::compile_checks;
    use crate::operator_catalog::collections::operators::select::types::Candidates;
    use crate::operator_catalog::concepts::select_execution::service::{
        ColumnWordsMatch, Fallibility, column_symbol_constraint, flatten_conjuncts, has_fallible,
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
    let pure = cached.map_or_else(|| has_fallible(&select.condition), |plan| plan.fallibility)
        == Fallibility::Pure;
    if !matches!(select.condition, Scalar::And(..)) {
        if pure
            && is_single
            && let Some(b_col) = bucketed_first
            && column_symbol_constraint(&select.condition, 0.into(), b_col)
                == ColumnWordsMatch::Matched
        {
            return SelectScanPlan {
                candidates,
                checks: FlatChecks::empty(),
            };
        }
        return SelectScanPlan {
            candidates,
            checks: FlatChecks::from_vec(compile_checks(&[&select.condition], columns)),
        };
    }
    let mut conjuncts = Vec::new();
    flatten_conjuncts(&select.condition, &mut conjuncts);
    if pure
        && is_single
        && let Some(b_col) = bucketed_first
    {
        conjuncts.retain(|conj| {
            column_symbol_constraint(conj, 0.into(), b_col) != ColumnWordsMatch::Matched
        });
    }
    SelectScanPlan {
        candidates,
        checks: FlatChecks::from_vec(compile_checks(&conjuncts, columns)),
    }
}

/// Fast single-source scan planner using precompiled `CompiledSelectPlan::single_checks` with zero allocs.
fn plan_single_select_scan<'a, C>(
    select: &'a Selection,
    bucketed_first: Option<ryo_table::ColumnNumber>,
    columns: &'a [&'a [C]],
    cached: Option<&CompiledSelectPlan>,
) -> SelectScanPlan<'a, C>
where
    C: ColumnRead,
{
    use crate::operator_catalog::collections::operators::select::types::Candidates;
    use crate::operator_catalog::concepts::select_execution::service::Fallibility;
    if let Some(plan) = cached
        && let Some(specs) = plan.single_checks.as_slice()
    {
        let skip_bucket_index = bucketed_first.is_some_and(|b_col| match &select.candidates {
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
        let skip_bucket = (plan.fallibility == Fallibility::Pure)
            .then_some(bucketed_first)
            .flatten();
        return SelectScanPlan {
            candidates,
            checks: crate::kernels::concepts::flat_eval::service::bind_tagged_checks(
                specs,
                skip_bucket,
                None,
                &select.condition,
                columns,
            ),
        };
    }
    plan_select_scan(select, 1.into(), bucketed_first, columns, cached)
}

/// Borrow the comparison binder installed on `service` for sibling concept trait impls.
pub(crate) fn compare_of<C, I>(service: &KernelsService<C, I>) -> &C {
    &service.compare
}

/// Borrow the observer installed on `service` for sibling concept trait impls.
pub(crate) fn instruments_of<C, I>(service: &KernelsService<C, I>) -> &I {
    &service.instruments
}

impl<C: Compare + Clone + Send + Sync, I: Instruments> KernelsService<C, I> {
    /// Install the comparison binder and instrumentation once.
    pub const fn new(compare: C, instruments: I) -> Self {
        Self {
            compare,
            instruments,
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
        R: Resources,
    {
        match resolve_input(run, owner, ordinal, slot)? {
            ResolvedInput::Ready(reader) => Ok(reader),
            ResolvedInput::Fact(fact) => {
                let reader = if run.buffers.as_ref().fills.contains(&fact.relation) {
                    read_filled_fact(run.buffers, run.inputs, fact, slot)?
                } else {
                    let start = self.instruments.enter(crate::run::constants::FILL.into());
                    let filled =
                        fill_and_read_fact(run.buffers, run.inputs, run.resources, fact, slot);
                    self.instruments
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
        R: Resources,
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
        R: Resources,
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
        R: Resources,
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
            self.instruments.leave(span, &[]);
        }
    }

    /// Evaluate one bound expression against row cursors using `self.compare`.
    fn evaluate_row<Col>(
        &self,
        term: &Scalar,
        columns: CursorSlices<'_, Col>,
        rows: &[RowNumber],
        answers: &mut crate::compare::types::AnswerBank,
        res: &mut impl ScalarWords,
    ) -> Result<ScalarCell, OperatorFault>
    where
        Col: ColumnRead,
    {
        Ok(match term {
            Scalar::Column(source, col, kind) => {
                ScalarCell(*kind, columns.cell(rows, *source, *col)?)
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
                let item = scalar_function(*function);
                match item.operation {
                    FunctionOperation::MakeText(write) => {
                        let mut values = Vec::with_capacity(arguments.len());
                        for argument in arguments {
                            values.push(self.evaluate_row(argument, columns, rows, answers, res)?);
                        }
                        make_text(write, &values, res)?
                    }
                    FunctionOperation::Predicate(_) => {
                        let [left_arg, right_arg] = arguments.as_slice() else {
                            return Err(OperatorFault::WrongBinding);
                        };
                        let left = self.evaluate_row(left_arg, columns, rows, answers, res)?;
                        let right = self.evaluate_row(right_arg, columns, rows, answers, res)?;
                        if item.name == Function::FloatTextGreaterOrEqual
                            && spelling_id(right).is_none()
                        {
                            return Ok(ScalarCell::from(false));
                        }
                        if matches!(item.name, Function::GlobAny | Function::Matches) {
                            return self
                                .evaluate_dynamic_pattern(item.name, left, right, answers, res);
                        }
                        let test = self
                            .compare
                            .bind(item.name, spelling(right, res).0.as_ref().into())?;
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
        use crate::kernels::concepts::band::schema::{BandHandled, PairContext};
        use crate::kernels::concepts::band::service::{BandPairTarget, run_pair};
        use crate::kernels::concepts::flat_eval::schema::FlatProjs;
        use crate::kernels::concepts::flat_eval::service::eval_proj;
        let [lhs, rhs] = inputs else {
            return Ok(BandHandled::Fallback);
        };
        let select = spec.select;
        let left_cols = crate::kernels::concepts::flat_eval::service::open_table_cursors(lhs)?;
        let right_cols = crate::kernels::concepts::flat_eval::service::open_table_cursors(rhs)?;
        let columns = [left_cols.as_slice(), right_cols.as_slice()];
        let cursor_view = CursorSlices::Inline(&columns);
        let width = select.values.len();
        let mut projections: Option<FlatProjs<'_, S::Cursor<'_>>> = None;
        let mut fields = Vec::new();
        let mut active_dedup_cols: Option<ActiveDedupCols> = None;
        let (mut seen_state, mut empty_emit) = (SeenState::Dirty, EmptyEmit::NoneYet);
        let (seen, answers) = (&mut *scratch.seen, &mut *scratch.answers);
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, cursor_view, rows, answers, resources)
        };
        let target = BandPairTarget {
            select,
            probe: &spec.args.probe,
            plan: spec.plan,
        };
        let ctx = PairContext {
            columns: &columns,
            bucketed: spec.bucketed,
            phase: spec.phase,
            reaches: spec.reaches,
            sharing: spec.sharing,
        };
        let outcome = run_pair(target, inputs, ctx, &mut eval, &mut |pair, eval_fn| {
            if width == 0 {
                Self::emit_empty_width(
                    writer,
                    operators::select::types::Multiplicity::Distinct,
                    &mut empty_emit,
                );
                return Ok(());
            }
            seen_state.ensure_clear(seen);
            let projs = projections.get_or_insert_with(|| {
                bind_or_compile_projs(spec.plan, &select.values, cursor_view)
            });
            if fields.is_empty() {
                let out = open_lazy(writer);
                fields
                    .extend(std::iter::repeat_with(|| ryo_table::TableFill::take(out)).take(width));
            }
            let active_slice = resolve_dedup_slice(
                spec.plan,
                spec.phase,
                &mut active_dedup_cols,
                &select.values,
            );
            let row_index = fields.first().map_or(0_usize, Vec::len);
            for (field, proj) in fields.iter_mut().zip(projs.as_slice().iter()) {
                field.push(eval_proj(proj, &pair, eval_fn)?);
            }
            let next_row = row_number_of(ryo_table::Count::from(row_index))?;
            if crate::run::concepts::resources::service::first_output_fields(
                seen,
                &fields,
                active_slice,
                next_row,
            ) == crate::run::concepts::row_groups::schema::Occurrence::Repeated
            {
                for field in &mut fields {
                    let _discarded = field.pop();
                }
            }
            Ok(())
        });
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
        use crate::kernels::concepts::band::service::{BandPairTarget, run_pair};
        use crate::kernels::concepts::flat_eval::schema::FlatProjs;
        use crate::kernels::concepts::flat_eval::service::eval_proj;
        use crate::operator_catalog::collections::operators::select::types::Multiplicity;
        use crate::operator_catalog::concepts::select_execution::service::{
            Fallibility, has_fallible,
        };
        let [lhs, rhs] = inputs else {
            return Ok(BandHandled::Fallback);
        };
        let select = spec.select;
        let fallibility = spec
            .plan
            .map_or_else(|| has_fallible(&select.condition), |plan| plan.fallibility);
        if fallibility == Fallibility::Fallible {
            return Ok(BandHandled::Fallback);
        }
        if select.multiplicity == Multiplicity::Distinct {
            return self.run_select_pair_distinct(spec, inputs, resources, writer, scratch);
        }
        let left_cols = crate::kernels::concepts::flat_eval::service::open_table_cursors(lhs)?;
        let right_cols = crate::kernels::concepts::flat_eval::service::open_table_cursors(rhs)?;
        let columns = [left_cols.as_slice(), right_cols.as_slice()];
        let cursor_view = CursorSlices::Inline(&columns);
        let width = select.values.len();
        let mut projections: Option<FlatProjs<'_, S::Cursor<'_>>> = None;
        let mut fields = Vec::new();
        let answers = &mut *scratch.answers;
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, cursor_view, rows, answers, resources)
        };
        let target = BandPairTarget {
            select,
            probe: &spec.args.probe,
            plan: spec.plan,
        };
        let ctx = PairContext {
            columns: &columns,
            bucketed: spec.bucketed,
            phase: spec.phase,
            reaches: spec.reaches,
            sharing: spec.sharing,
        };
        let outcome = run_pair(target, inputs, ctx, &mut eval, &mut |pair, eval_fn| {
            if width == 0 {
                writer.row(&[]);
                return Ok(());
            }
            let projs = projections.get_or_insert_with(|| {
                bind_or_compile_projs(spec.plan, &select.values, cursor_view)
            });
            if fields.is_empty() {
                let out = open_lazy(writer);
                fields
                    .extend(std::iter::repeat_with(|| ryo_table::TableFill::take(out)).take(width));
            }
            for (field, proj) in fields.iter_mut().zip(projs.as_slice().iter()) {
                field.push(eval_proj(proj, &pair, eval_fn)?);
            }
            Ok(())
        });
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
        S: TableRead,
        Store: Tables,
    {
        if inputs.iter().any(|reader| usize::from(reader.rows()) == 0)
            || self.run_select_pair(spec, inputs, resources, writer, scratch)?
                == crate::kernels::concepts::band::schema::BandHandled::Handled
        {
            return Ok(());
        }
        self.run_select_general(spec, inputs, resources, writer, scratch)
    }

    /// General candidate-scan `Select` loop using stack-inline cursors for 1..=2 inputs.
    fn run_select_general<S, Store>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut LazyWriter<'_, Store>,
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<(), OperatorFault>
    where
        S: TableRead,
        Store: Tables,
    {
        use crate::kernels::concepts::flat_eval::{
            schema::FlatProjs,
            service::{bind_projections, compile_projections},
        };
        let select = spec.select;
        match inputs {
            [only] => {
                let c0 = crate::kernels::concepts::flat_eval::service::open_table_cursors(only)?;
                let cols = [c0.as_slice()];
                let plan = plan_single_select_scan(select, spec.bucketed[0], &cols, spec.plan);
                let projections = spec.plan.map(|cached| {
                    bind_projections(cached.proj_specs.as_slice(), &select.values, &cols)
                });
                let scan = GeneralScan {
                    columns: CursorSlices::Inline(&cols),
                    plan,
                    projections,
                };
                self.run_select_general_cols(spec, inputs, scan, resources, writer, scratch)
            }
            [lhs, rhs] => {
                let c0 = crate::kernels::concepts::flat_eval::service::open_table_cursors(lhs)?;
                let c1 = crate::kernels::concepts::flat_eval::service::open_table_cursors(rhs)?;
                let cols = [c0.as_slice(), c1.as_slice()];
                let plan = plan_select_scan(select, 2.into(), spec.bucketed[0], &cols, spec.plan);
                let projections = spec.plan.map(|cached| {
                    bind_projections(cached.proj_specs.as_slice(), &select.values, &cols)
                });
                let scan = GeneralScan {
                    columns: CursorSlices::Inline(&cols),
                    plan,
                    projections,
                };
                self.run_select_general_cols(spec, inputs, scan, resources, writer, scratch)
            }
            many => {
                let cols = many
                    .iter()
                    .map(crate::operator_catalog::concepts::columns::service::all_columns)
                    .collect::<Result<Vec<_>, _>>()?;
                let plan = plan_select_scan(
                    select,
                    many.len().into(),
                    spec.bucketed[0],
                    &cols,
                    spec.plan,
                );
                let projections = Some(FlatProjs::from_vec(compile_projections(
                    &select.values,
                    &cols,
                )));
                let scan = GeneralScan {
                    columns: CursorSlices::Owned(&cols),
                    plan,
                    projections,
                };
                self.run_select_general_cols(spec, inputs, scan, resources, writer, scratch)
            }
        }
    }

    /// Execute the general candidate-scan `Select` loop over pre-opened cursor slices.
    fn run_select_general_cols<'i, S, Store>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &'i [S],
        general: GeneralScan<'_, S::Cursor<'i>>,
        resources: &mut impl Resources,
        writer: &mut LazyWriter<'_, Store>,
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<(), OperatorFault>
    where
        S: TableRead,
        Store: Tables,
    {
        use crate::kernels::concepts::flat_eval::schema::FlatVerdict;
        use crate::kernels::concepts::flat_eval::service::{eval_checks, eval_proj};
        use crate::operator_catalog::collections::operators::select::types::Multiplicity;
        use crate::run::concepts::resources::service::first_output_fields;
        use crate::run::concepts::row_groups::schema::Occurrence;
        let GeneralScan {
            columns,
            plan,
            mut projections,
        } = general;
        let select = spec.select;
        let multi_distinct = inputs.len() > 1 && select.multiplicity == Multiplicity::Distinct;
        let empty_mode = if multi_distinct {
            Multiplicity::Distinct
        } else {
            Multiplicity::All
        };
        let unique = Self::unique_columns_for_select(select, inputs, spec.phase)?;
        let width = select.values.len();
        let (mut fields, mut active_dedup_cols): (
            Vec<Vec<ryo_table::CellWord>>,
            Option<ActiveDedupCols>,
        ) = (Vec::new(), None);
        let (mut seen_state, mut empty_emit, mut last_hit) =
            (SeenState::Dirty, EmptyEmit::NoneYet, RowHit::Miss);
        let mut scan = open_select_scan(plan.candidates, spec, inputs)?;
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, columns, rows, scratch.answers, resources)
        };
        let outcome = (|| -> Result<(), OperatorFault> {
            while let Some(current) = next_candidate(&mut scan, last_hit)? {
                if plan.checks.state() == ryo_tree::Presence::Present
                    && eval_checks(plan.checks.as_slice(), current, &mut eval)?
                        == FlatVerdict::Fails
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
                    Self::emit_empty_width(writer, empty_mode, &mut empty_emit);
                    continue;
                }
                let projs = projections.get_or_insert_with(|| {
                    bind_or_compile_projs(spec.plan, &select.values, columns)
                });
                if fields.is_empty() {
                    let out = open_lazy(writer);
                    fields.extend(
                        std::iter::repeat_with(|| ryo_table::TableFill::take(out)).take(width),
                    );
                }
                let row_index = fields.first().map_or(0_usize, Vec::len);
                for (field, proj) in fields.iter_mut().zip(projs.as_slice().iter()) {
                    field.push(eval_proj(proj, current, &mut eval)?);
                }
                if multi_distinct {
                    seen_state.ensure_clear(scratch.seen);
                    let active = resolve_dedup_slice(
                        spec.plan,
                        spec.phase,
                        &mut active_dedup_cols,
                        &select.values,
                    );
                    let next = row_number_of(ryo_table::Count::from(row_index))?;
                    if first_output_fields(scratch.seen, &fields, active, next)
                        == Occurrence::Repeated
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
        S: Tables,
        P: PlanInputs<S>,
        R: Resources,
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
        let plan = select_plan::get_or_compile_select_plan(
            step.as_ref().as_ref(),
            ryo_table::Count::from(bound.source_shapes.len()),
        );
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
                            sharing:
                                [crate::kernels::concepts::band::schema::SourceSharing::SingleUse;
                                    2],
                            plan,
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
        meta: SelectReaderMeta<'_>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
            self.instruments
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
                    bucketed: meta.bucketed,
                    phase,
                    reaches: meta.reaches,
                    sharing: meta.sharing,
                    plan: meta.plan,
                },
                sources,
                run.resources,
                &mut out,
                &mut scratch,
            );
            if let Some(start) = band {
                self.instruments.leave(start, &[]);
            }
            finish_lazy(out, answer)?
        };
        publish_optional(run, result);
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
        R: Resources,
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
            crate::run::service::counted(run.buffers, target_id);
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
            let left_on = crate::operator_catalog::concepts::columns::service::ordinal(
                left_shape, left_name,
            )?;
            let right_on = crate::operator_catalog::concepts::columns::service::ordinal(
                right_shape,
                right_name,
            )?;
            (keyed::pair_probe_eligibility(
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

    /// Load a cached step recipe for `(id, node)` or prepare and cache it on this worker.
    fn load_or_prepare_step<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        id: PlanNodeId,
        node: &BoundNode,
    ) -> Result<std::sync::Arc<PreparedStep>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        if let Some(found) = cached_recipe(run.buffers, id, node) {
            return Ok(found);
        }
        let shapes = node.source_shapes.iter().collect::<Vec<_>>();
        let built = self.prepare(
            run.program,
            id,
            &shapes,
            run.inputs.kind_words(),
            run.resources.symbols(),
        )?;
        store_recipe(run.buffers, id, node, built)
    }

    /// Compute the next keyed descent step into `other_ord` after filtering `filtered_source`.
    fn next_select_descent<D, Store, P, R>(
        run: &Evaluation<'_, D, Store, P, R>,
        target_node: &BoundNode,
        other_ord: SourceOrdinal,
        filtered_source: &Store::Table,
        filtered_rows: ryo_table::RowCount,
    ) -> Result<Option<NextDescent<Store::DistinctKeys>>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
    {
        use crate::prepare::types::Producer;
        if let (Some(step), Some(Producer::Node(other_id))) = (
            target_node.binding.as_ref(),
            target_node.producers.get(usize::from(other_ord)),
        ) && let BoundOperation::Select(inner_sel) = &step.as_ref().as_ref().data
            && let Some(eq_cols) =
                keyed::pair_equijoin_columns(inner_sel, other_ord, &target_node.source_shapes)
            && keyed::pair_probe_eligibility(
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
                .each_key(filtered_source, eq_cols.kept);
            Ok(Some(NextDescent {
                target_id: *other_id,
                target_col: eq_cols.partner,
                keys: next_keys,
            }))
        } else {
            Ok(None)
        }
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
        R: Resources,
    {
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
        let filtered_source = if let Some(native_gathered) =
            crate::run::concepts::native_keyed::service::gather_tree_keys(
                run,
                target_node,
                keyed_ord,
                sel_key.term.column,
                &keys,
            )? {
            native_gathered
        } else {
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
            if source_rows != 0
                && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows)
            {
                probe.phase = Some(PairProbePhase::Unwind { current: None });
                return Ok(None);
            }
            let Some(keyed_shape) = target_node.source_shapes.get(usize::from(keyed_ord)) else {
                return Err(OperatorFault::MissingInput);
            };
            gather_keys_ordered(
                run.buffers,
                keyed_shape,
                &keyed_reader,
                sel_key.term.column,
                keys,
                policy,
            )?
        };
        let filtered_rows = run.buffers.as_ref().store.read(&filtered_source).rows();
        if usize::from(filtered_rows) == 0 {
            run.buffers.as_mut().store.release(filtered_source);
            crate::run::concepts::native_keyed::service::validate_tree_input(
                run,
                target_node,
                other_ord,
            )?;
            crate::run::service::counted(run.buffers, target_id);
            let empty = keyed::empty_table_of(run.buffers, target_id, &target_node.shape)?;
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(empty),
            });
            return Ok(None);
        }
        let eq_next = Self::next_select_descent(
            run,
            target_node,
            other_ord,
            &filtered_source,
            filtered_rows,
        )?;
        probe.stack.push(PendingPairFrame::Select {
            id: target_id,
            node: target_node,
            args: sel_key.arguments,
            other_source: other_ord,
            filtered_source,
        });
        probe.phase = Some(match eq_next {
            Some(NextDescent {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
            }) => PairProbePhase::Descend {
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
        Store: Tables + 't,
        P: PlanInputs<Store>,
        R: Resources,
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
        R: Resources,
    {
        let next = if let Some(right_owned) = current {
            let out = {
                let right_read = run.buffers.as_ref().store.read(&right_owned);
                keyed::finish_restricted_anti_elided(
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
                Ok(fallback) => keyed::finish_restricted_anti_elided(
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
        crate::run::service::counted(run.buffers, id);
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        let step_result = self.load_or_prepare_step(run, frame.id, frame.node);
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
            let plan = select_plan::get_or_compile_select_plan(
                step.as_ref().as_ref(),
                ryo_table::Count::from(frame.node.source_shapes.len()),
            );
            let spec = SelectSpec {
                select: selection,
                args: frame.args,
                bucketed: [None, None],
                phase,
                reaches: [ryo_table::KeyReach::EveryPiece; 2],
                sharing: [crate::kernels::concepts::band::schema::SourceSharing::SingleUse; 2],
                plan,
            };
            if let Some(other_owned) = current.as_ref() {
                let other_read = run.buffers.as_ref().store.read(other_owned);
                return self.run_restricted_pair_table(
                    run,
                    frame,
                    spec,
                    &filtered_source,
                    other_read,
                );
            }
            let slot = OnceCell::new();
            let condition = operators::select::item::condition(selection);
            let used_cols = used_cols_for(plan, condition, &selection.values, frame.other_source);
            let native = crate::run::concepts::native_keyed::service::partner_for_table(
                run,
                frame.node,
                condition,
                frame.other_source,
                &filtered_source,
                used_cols,
                &slot,
            )?;
            match native {
                crate::run::concepts::native_keyed::schema::NativePartner::Matched(other_read) => {
                    self.run_restricted_pair_table(run, frame, spec, &filtered_source, other_read)
                }
                crate::run::concepts::native_keyed::schema::NativePartner::Empty => {
                    keyed::empty_table_of(run.buffers, frame.id, &frame.node.shape)
                }
                crate::run::concepts::native_keyed::schema::NativePartner::Declined => {
                    let other_read = self.pull_ready(run, frame.id, frame.other_source, &slot)?;
                    self.run_restricted_pair_table(run, frame, spec, &filtered_source, other_read)
                }
            }
        });
        if let Some(other_owned) = current {
            run.buffers.as_mut().store.release(other_owned);
        }
        run.buffers.as_mut().store.release(filtered_source);
        let table = result?;
        crate::run::service::counted(run.buffers, frame.id);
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
                node: frame_node,
                other_source: frame_other,
                ..
            }) => {
                let (missing_id, missing_ord) = (*frame_id, *frame_other);
                let native_ready = current.is_none()
                    && frame_node.binding.as_ref().is_some_and(|step| {
                        match &step.as_ref().as_ref().data {
                            BoundOperation::Select(sel) => {
                                crate::run::concepts::native_keyed::service::can_probe_partner(
                                    run,
                                    frame_node,
                                    operators::select::item::condition(sel),
                                    missing_ord,
                                ) == ryo_tree::Presence::Present
                            }
                            BoundOperation::Read
                            | BoundOperation::Pattern(_)
                            | BoundOperation::Ranks(_)
                            | BoundOperation::Columns(_)
                            | BoundOperation::Rows(_) => false,
                        }
                    });
                if current.is_none()
                    && !native_ready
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
        let plan = select_plan::get_or_compile_select_plan(
            step.as_ref().as_ref(),
            ryo_table::Count::from(entry.entry_node.source_shapes.len()),
        );
        let spec = SelectSpec {
            select: selection,
            args: entry.entry_args,
            bucketed: [None, None],
            phase: crate::kernels::concepts::band::schema::PairPhase::SingleFileClean,
            reaches: [ryo_table::KeyReach::EveryPiece; 2],
            sharing: [crate::kernels::concepts::band::schema::SourceSharing::SingleUse; 2],
            plan,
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
            finish_lazy(out, outcome)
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        use crate::kernels::concepts::subgraph::schema::SlotAvailability;
        use crate::kernels::concepts::subgraph::service::subgraph_slots_availability;
        use crate::prepare::types::StepScope;
        use crate::run::concepts::writers::service::gather_keys_ordered;
        use crate::run::types::{NodeRows, TableHandle};
        let SubgraphDescent {
            target_id,
            target_col,
            keys,
            policy,
        } = descent;
        for ext_id in entry.external_nodes {
            if matches!(
                crate::run::service::rows(run.buffers, *ext_id),
                NodeRows::Absent
            ) {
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
        let source_rows = usize::from(keyed_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(2) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(keyed_shape) = entry
            .entry_node
            .source_shapes
            .get(usize::from(entry.keyed_source))
        else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_source = gather_keys_ordered(
            run.buffers,
            keyed_shape,
            &keyed_reader,
            entry.keyed_col,
            keys,
            policy,
        )?;
        if usize::from(run.buffers.as_ref().store.read(&filtered_source).rows()) == 0 {
            run.buffers.as_mut().store.release(filtered_source);
            crate::run::service::install(
                run.buffers,
                entry.entry_id,
                NodeTable::Empty,
                StepScope::PerFile,
            );
            crate::run::service::counted(run.buffers, entry.entry_id);
            probe.phase = Some(PairProbePhase::RunSubgraph {
                target_id,
                subgraph_nodes: entry.subgraph_nodes,
            });
            return Ok(Some(target_id));
        }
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
        crate::run::service::install(run.buffers, entry.entry_id, installed, StepScope::PerFile);
        crate::run::service::counted(run.buffers, entry.entry_id);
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
                    let owned = match crate::run::service::table(run.buffers, target_id) {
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
                    crate::run::service::clear_temporary_subgraph(run.buffers, subgraph_nodes);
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
            crate::run::service::rows(run.buffers, *partner_id),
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
        if keyed::pair_probe_eligibility(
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
        lookup: PartnerLookup<'_, 'r>,
        kept: &Store::Reader<'r>,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairPartner<'r, Store>, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        use crate::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
        let PartnerLookup {
            node,
            select,
            partner,
            plan,
        } = lookup;
        let kept_ord = select_order::kept_ordinal(partner);
        let owner = run.node;
        let condition = operators::select::item::condition(select);
        let used_cols = used_cols_for(plan, condition, &select.values, partner);
        let partner_slot = &run.frame_slots[1];
        if state.pair_probe.is_none() {
            match crate::run::concepts::native_keyed::service::partner(
                run,
                condition,
                used_cols,
                partner,
                kept,
                partner_slot,
            )? {
                NativePartner::Matched(reader) => {
                    return Ok(PairPartner::Ready {
                        reader,
                        bucket: None,
                        ownership: PrimaryOwnership::Ephemeral,
                    });
                }
                NativePartner::Empty => {
                    run.output = NodeTable::Empty;
                    return Ok(PairPartner::Suspend(KernelProgress::Done));
                }
                NativePartner::Declined => {}
            }
            match crate::run::concepts::native_keyed::service::select_bucket(
                run,
                partner,
                condition,
                used_cols,
                partner_slot,
            )? {
                BucketedScan::Matched(bucketed) => {
                    return Ok(PairPartner::Ready {
                        reader: bucketed.reader,
                        bucket: bucketed.column,
                        ownership: PrimaryOwnership::Ephemeral,
                    });
                }
                BucketedScan::Empty => {
                    run.output = NodeTable::Empty;
                    return Ok(PairPartner::Suspend(KernelProgress::Done));
                }
                BucketedScan::Declined => {}
            }
        }
        let active_probe = if state.pair_probe.is_some() {
            ProbeActive::Active
        } else {
            ProbeActive::Idle
        };
        let outcome = if is_pair_probe_candidate(run, node, partner, active_probe)
            == ProbeCandidate::Candidate
        {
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
                    ownership: PrimaryOwnership::Ephemeral,
                })
            }
            PairProbeOutcome::Fallback => {
                if let Some(id) = execute::missing_node(run, owner, partner)? {
                    return Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)));
                }
                Ok(PairPartner::Ready {
                    reader: self.pull_ready(run, owner, partner, partner_slot)?,
                    bucket: None,
                    ownership: PrimaryOwnership::Retained,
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
        plan: Option<&CompiledSelectPlan>,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        let owner = run.node;
        let condition = operators::select::item::condition(select);
        let partner = select_order::choose_pair_partner_with_hints(
            run.program,
            node,
            run.buffers,
            condition,
            &args.probe,
            plan.map(|compiled| compiled.has_bucket_filter),
        );
        let kept_ord = select_order::kept_ordinal(partner);
        if run.primary_reader.is_none() {
            let kept_used = used_cols_for(plan, condition, &select.values, kept_ord);
            match crate::run::concepts::native_keyed::service::select_bucket(
                run,
                kept_ord,
                condition,
                kept_used,
                &run.frame_slots[0],
            )? {
                crate::run::concepts::native_keyed::schema::BucketedScan::Matched(bucketed) => {
                    run.primary_reader = Some(bucketed.reader);
                    state.primary_counted = PrimaryCount::Counted;
                    state.primary_bucket = bucketed.column;
                    state.primary_ownership = PrimaryOwnership::Ephemeral;
                }
                crate::run::concepts::native_keyed::schema::BucketedScan::Empty => {
                    run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                crate::run::concepts::native_keyed::schema::BucketedScan::Declined => {}
            }
        }
        if let Some(done) = self.ensure_nonempty_primary(run, owner, kept_ord, state)? {
            return Ok(done);
        }
        let kept = execute::take_primary(run)?;
        let lookup = PartnerLookup {
            node,
            select,
            partner,
            plan,
        };
        let (matched, partner_bucket, partner_ownership) =
            match self.resolve_pair_partner(run, lookup, &kept, state)? {
                PairPartner::Ready {
                    reader,
                    bucket,
                    ownership,
                } => (reader, bucket, ownership),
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
        let sharing = select_order::order_pair_readers(
            partner,
            source_sharing_of(
                run.program,
                run.buffers,
                node,
                kept_ord,
                state.primary_ownership,
            ),
            source_sharing_of(run.program, run.buffers, node, partner, partner_ownership),
        );
        let reaches = if matches!(
            run.inputs.phase(),
            crate::run::types::RunPhase::AfterLastFile(_)
        ) {
            let tables = select_order::order_pair_readers(
                partner,
                run.frame_slots[0].get(),
                run.frame_slots[1].get(),
            );
            select_candidate_reaches(&run.buffers.as_ref().store, &select.candidates, &tables)
        } else {
            [ryo_table::KeyReach::EveryPiece; 2]
        };
        self.finish_select_readers(
            run,
            select,
            args,
            &sources,
            SelectReaderMeta {
                bucketed,
                reaches,
                sharing,
                plan,
            },
        )
    }

    /// Advance a single-source `Call::Select` with native `select_bucket` shortcut.
    fn step_select_single<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        node: &BoundNode,
        select: &Selection,
        args: &SelectArguments,
        plan: Option<&CompiledSelectPlan>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        let owner = run.node;
        let slot = OnceCell::new();
        let condition = operators::select::item::condition(select);
        let used0 = used_cols_for(plan, condition, &select.values, 0.into());
        let (source, bucket_col, ownership) =
            match crate::run::concepts::native_keyed::service::select_bucket(
                run,
                0.into(),
                condition,
                used0,
                &slot,
            )? {
                crate::run::concepts::native_keyed::schema::BucketedScan::Matched(bucketed) => (
                    bucketed.reader,
                    bucketed.column,
                    PrimaryOwnership::Ephemeral,
                ),
                crate::run::concepts::native_keyed::schema::BucketedScan::Empty => {
                    run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                crate::run::concepts::native_keyed::schema::BucketedScan::Declined => {
                    if let Some(id) = execute::missing_node(run, owner, 0.into())? {
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    (
                        self.pull_ready(run, owner, 0.into(), &slot)?,
                        None,
                        PrimaryOwnership::Retained,
                    )
                }
            };
        if usize::from(source.rows()) == 0 {
            run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let sharing0 = source_sharing_of(run.program, run.buffers, node, 0.into(), ownership);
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
        self.finish_select_readers(
            run,
            select,
            args,
            &[source],
            SelectReaderMeta {
                bucketed: [bucket_col, None],
                reaches,
                sharing: [
                    sharing0,
                    crate::kernels::concepts::band::schema::SourceSharing::Shared,
                ],
                plan,
            },
        )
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
                .instruments
                .enter(crate::kernels::constants::ADJACENCY.into());
            let dest = select_kernel::index_seeded::<Store>(
                &mut run.buffers.as_mut().graph,
                &target,
                &edges,
            );
            self.instruments.leave(start, &[]);
            select_kernel::finish_seeded_table(run, &target, &driving, &dest?)?;
            return Ok(KernelProgress::Done);
        }
        let plan = select_plan::get_or_compile_select_plan(
            step,
            ryo_table::Count::from(node.source_shapes.len()),
        );
        if node.source_shapes.len() == 2 {
            return self.step_select_pair(run, node, select, args, plan, state);
        }
        if node.source_shapes.len() == 1 {
            return self.step_select_single(run, node, select, args, plan);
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
            SelectReaderMeta {
                bucketed: [None, None],
                reaches: [ryo_table::KeyReach::EveryPiece; 2],
                sharing: [crate::kernels::concepts::band::schema::SourceSharing::Shared; 2],
                plan,
            },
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
                keyed::apply_union_probe(run.buffers, rt, mapping, &lhs, &rhs)?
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
                    crate::run::service::counted(run.buffers, id);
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
    {
        let owner = run.node;
        if let Some(done) = self.ensure_nonempty_primary(run, owner, 0.into(), state)? {
            return Ok(done);
        }
        if state.probe_span.is_none() {
            state.probe_span = Some(
                self.instruments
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
                        current = Some(keyed::unwind_anti_frame(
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
                        keyed::finish_anti_owned(run, node, args, &left, owned)?;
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
                    sets::finish_antijoin(run, node, args, &left, &right, slot.get())?;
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
        R: Resources,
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
                non_empty.push(operators::union::item::UnionSource {
                    input: 0.into(),
                    reader: left,
                });
            }
            if usize::from(right.rows()) > 0 {
                non_empty.push(operators::union::item::UnionSource {
                    input: 1.into(),
                    reader: right,
                });
            }
            if non_empty.is_empty() {
                run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            sets::union_many(run, node, step, &non_empty)?;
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
                non_empty.push(operators::union::item::UnionSource {
                    input: ord.into(),
                    reader,
                });
            }
        }
        if non_empty.is_empty() {
            run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        sets::union_many(run, node, step, &non_empty)?;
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
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
                sets::finish_base(run, slot, rows, mark)?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Paired => {
                let first = select_order::choose_paired_first(run.program, node, run.buffers);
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
                execute::run_paired(run, node, &left, &right)?;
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
                    .instruments
                    .enter(crate::kernels::constants::RENDER.into());
                let answer = unary::run_render(run, node, args, &source);
                self.instruments.leave(start, &[]);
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
                execute::run_standard(run, node, step, primary.as_ref(), extras)?;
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
                    crate::run::service::clear_temporary_subgraph(run.buffers, subgraph_nodes);
                }
                Some(PairProbePhase::Descend { .. } | PairProbePhase::Unwind { current: None })
                | None => {}
            }
            keyed::release_pending_pairs(run.buffers, std::mem::take(&mut probe.stack));
        }
        self.leave_probe(&mut state);
    }
}

impl<C, I> KernelsService<C, I> {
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

impl<Store: Tables, C: Compare + Clone + Send + Sync, I: Instruments> Kernels<Store>
    for KernelsService<C, I>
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
        R: Resources,
    {
        let run = run.as_mut();
        let node = check_step_ready(run.program, run.buffers, run.node, step)?;
        let mut state = KernelState {
            primary_counted: PrimaryCount::Pending,
            primary_bucket: None,
            primary_ownership: PrimaryOwnership::Retained,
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
