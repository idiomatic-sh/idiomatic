//! Evaluate pair and general SELECT plans over the same opened writer and projection state.
use super::interface::SelectionPathsServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::interface::BandServicePort as _;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::band_paths::types::PairContext;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort as _;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::flat_eval::schema::{
    FlatVerdict, INLINE_TABLE_CURSORS, ProjectionSource, SelectionFilter, TableCursors,
};
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::kernels::types::SelectScratch;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, CompiledProjSpec, Fallibility, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateRowsServicePort as _;
use crate::operator_catalog::concepts::candidate_cursor::schema::{CandidatePlan, CandidateStep};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::Occurrence;
use instrumentation::Instruments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, RowHit, RowNumber};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::cell::OnceCell;

/// Scan-scoped compiler borrowing the selected binding and the current columns.
type Compiler<'a, B, C> =
    <<B as SelectionBindingServicePort>::Flat as FlatEvalServicePort>::Compiler<'a, C>;
/// Scan-scoped cursor over the validated candidate path.
type SelectedCursor<'a, B, S> =
    <<B as SelectionBindingServicePort>::Candidates as CandidateCursorServicePort>::CandidateCursor<
        'a,
        S,
    >;

/// Whether an empty-width distinct select has already emitted its single empty row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyEmit {
    /// No empty row emitted yet.
    NoneYet,
    /// One empty row has already been emitted.
    Emitted,
}

/// Direct per-output-column reader for two-source `Select`, avoiding `FlatProjections` dispatch.
#[derive(Clone, Copy)]
enum DirectPairCol<'a, C> {
    /// Contiguous cell slice on source 0 (`left`).
    LeftContiguous(&'a [CellWord]),
    /// Contiguous cell slice on source 1 (`right`).
    RightContiguous(&'a [CellWord]),
    /// Translated column cursor on source 0 (`left`).
    LeftCursor(C),
    /// Translated column cursor on source 1 (`right`).
    RightCursor(C),
    /// Constant literal cell word.
    Const(CellWord),
}

/// Inline capacity of [`DirectPairCols`] covering the vast majority of two-source projections with zero heap allocation.
const INLINE_PAIR_PROJS: usize = 8;

/// Stack-inline or spilled list of [`DirectPairCol`] entries for one two-source `Select`.
enum DirectPairCols<'a, C> {
    /// Up to 8 output columns stored inline on the stack.
    Inline {
        /// Inline storage of direct column readers.
        cols: [DirectPairCol<'a, C>; INLINE_PAIR_PROJS],
        /// Number of populated entries (`1..=INLINE_PAIR_PROJS`).
        len: Count,
    },
    /// Heap fallback for projections wider than 8 columns.
    Spilled(Vec<DirectPairCol<'a, C>>),
}

/// Read one projected cell from `col` for `[left_row, right_row]`.
#[inline]
fn direct_pair_word<C>(col: DirectPairCol<'_, C>, rows: [RowNumber; 2]) -> CellWord
where
    C: ryo_table::column_read::interface::ColumnReadServicePort,
{
    match col {
        DirectPairCol::LeftContiguous(slice) => {
            let pos = usize::try_from(u32::from(rows[0])).unwrap_or(usize::MAX);
            slice.get(pos).copied().unwrap_or(CellWord::from(u64::MAX))
        }
        DirectPairCol::RightContiguous(slice) => {
            let pos = usize::try_from(u32::from(rows[1])).unwrap_or(usize::MAX);
            slice.get(pos).copied().unwrap_or(CellWord::from(u64::MAX))
        }
        DirectPairCol::LeftCursor(cursor) => cursor.at(rows[0]),
        DirectPairCol::RightCursor(cursor) => cursor.at(rows[1]),
        DirectPairCol::Const(word) => word,
    }
}

/// Borrow the resolved [`DirectPairCol`] entries as a contiguous slice.
#[inline]
fn direct_pair_slice<'a, 'b, C>(cols: &'b DirectPairCols<'a, C>) -> &'b [DirectPairCol<'a, C>] {
    match cols {
        DirectPairCols::Inline { cols, len } => cols.get(..usize::from(*len)).unwrap_or(&[]),
        DirectPairCols::Spilled(vec) => vec.as_slice(),
    }
}

/// Resolve stack-inline direct column readers for a two-source `Select` when all projections are pure columns or constants.
fn resolve_pair_direct<'a, C>(
    left_cols: &'a [C],
    right_cols: &'a [C],
    select: &Selection,
) -> Option<DirectPairCols<'a, C>>
where
    C: ryo_table::column_read::interface::ColumnReadServicePort + Copy,
{
    let specs = select.plan.proj_specs.as_ref()?.as_ref();
    if specs.is_empty() {
        return None;
    }
    let mut inline = [DirectPairCol::Const(CellWord::from(0_u64)); INLINE_PAIR_PROJS];
    let mut len = 0_usize;
    let mut spilled: Option<Vec<DirectPairCol<'a, C>>> = None;
    for &spec in specs {
        let entry = match spec {
            CompiledProjSpec::Value(word) => DirectPairCol::Const(word),
            CompiledProjSpec::Column { src, col } => {
                let idx = usize::try_from(u32::from(col)).ok()?;
                match usize::from(src) {
                    0_usize => {
                        let cursor = left_cols.get(idx)?;
                        match cursor.direct_slice() {
                            DirectSlice::Contiguous(slice) => DirectPairCol::LeftContiguous(slice),
                            DirectSlice::Translated => DirectPairCol::LeftCursor(*cursor),
                        }
                    }
                    1_usize => {
                        let cursor = right_cols.get(idx)?;
                        match cursor.direct_slice() {
                            DirectSlice::Contiguous(slice) => DirectPairCol::RightContiguous(slice),
                            DirectSlice::Translated => DirectPairCol::RightCursor(*cursor),
                        }
                    }
                    _ => return None,
                }
            }
            CompiledProjSpec::Fallback(_) => return None,
        };
        if let Some(vec) = &mut spilled {
            vec.push(entry);
        } else if let Some(slot) = inline.get_mut(len) {
            *slot = entry;
            len += 1_usize;
        } else {
            let mut vec = Vec::with_capacity(specs.len());
            vec.extend_from_slice(&inline);
            vec.push(entry);
            spilled = Some(vec);
        }
    }
    Some(match spilled {
        Some(vec) => DirectPairCols::Spilled(vec),
        None => DirectPairCols::Inline {
            cols: inline,
            len: Count::from(len),
        },
    })
}

/// Append one direct two-source row across all output columns, lazily taking pooled column buffers.
#[inline]
fn append_direct_pair_row<C, W>(
    direct: &[DirectPairCol<'_, C>],
    rows: [RowNumber; 2],
    fields: &mut Vec<Vec<CellWord>>,
    writer: &mut W,
) where
    C: ryo_table::column_read::interface::ColumnReadServicePort + Copy,
    W: ProjectionWriterServicePort,
{
    ensure_projected_fields(fields, writer, direct.len());
    for (field, &col) in fields.iter_mut().zip(direct) {
        field.push(direct_pair_word(col, rows));
    }
}

/// Active output column ordinals participating in two-source `Select` deduplication, avoiding heap
/// allocation for the common `<= 4` column projections.
enum ActiveDedupCols {
    /// Up to four column ordinals stored inline on the stack.
    Inline {
        /// Inline storage of active column ordinals.
        cols: [ColumnNumber; 4],
        /// Number of populated entries in `cols` (`0..=4`).
        len: Count,
    },
    /// Heap fallback for projections wider than four non-elided columns.
    Spilled(Vec<ColumnNumber>),
}

impl ActiveDedupCols {
    /// Collect output column ordinals for deduplication, eliding `CellKind::File` when `elide_file`.
    fn collect(values: &[Scalar], phase: PairPhase) -> Self {
        let elide_file = phase == PairPhase::SingleFileClean;
        let mut inline = [ColumnNumber::from(0_u32); 4];
        let mut len = 0_usize;
        let mut spilled: Option<Vec<ColumnNumber>> = None;
        for (idx, expr) in values.iter().enumerate() {
            let Ok(col_u32) = u32::try_from(idx) else {
                continue;
            };
            let is_file = matches!(expr, Scalar::Column(_, _, CellKind::File));
            if elide_file && is_file {
                continue;
            }
            let col = ColumnNumber::from(col_u32);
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
                len: Count::from(len),
            }
        }
    }

    /// Borrow the active column ordinals as a contiguous slice.
    fn as_slice(&self) -> &[ColumnNumber] {
        match self {
            Self::Inline { cols, len } => cols.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Spilled(vec) => vec.as_slice(),
        }
    }
}

/// Opened per-source cursor sets kept stack-inline for 1..=2 inputs and spilled for 0 or 3+.
enum OpenedInputs<C> {
    /// One input source opened inline on the stack.
    One([TableCursors<C>; 1]),
    /// Two input sources opened inline on the stack.
    Two([TableCursors<C>; 2]),
    /// Zero or three-plus input sources opened on the heap.
    Many(Vec<TableCursors<C>>),
}

/// Build the projection compilation input, using precompiled specs when available.
fn projection_source(select: &Selection) -> ProjectionSource<'_> {
    match select.plan.proj_specs.as_ref() {
        Some(specs) => ProjectionSource::Precompiled {
            values: &select.values,
            specs: specs.as_ref(),
        },
        None => ProjectionSource::Dynamic(&select.values),
    }
}

/// Borrow precomputed deduplication column ordinals for `phase` when `select.plan` is compiled.
fn cached_dedup_cols(select: &Selection, phase: PairPhase) -> Option<&[ColumnNumber]> {
    select.plan.dedup_cols.as_ref().map(|cols| {
        if phase == PairPhase::SingleFileClean {
            cols.clean.as_ref()
        } else {
            cols.general.as_ref()
        }
    })
}

/// Resolve active deduplication columns from `cached`, lazily collecting from `values` otherwise.
fn resolve_dedup_cols<'a>(
    cached: Option<&'a [ColumnNumber]>,
    fallback: &'a mut Option<ActiveDedupCols>,
    values: &[Scalar],
    phase: PairPhase,
) -> &'a [ColumnNumber] {
    cached.unwrap_or_else(|| {
        fallback
            .get_or_insert_with(|| ActiveDedupCols::collect(values, phase))
            .as_slice()
    })
}

/// The worker retains its recorder and borrows the scan inputs for each projection.
#[derive(Clone)]
pub(super) struct SelectionPathsService<I, O = (), B = (), S = (), W = (), R = (), A = ()> {
    /// Worker recorder used for individual path attempts.
    kit: I,
    /// Selected projection compiler and scalar evaluator.
    owner: O,
    /// The same selection used to open this scan.
    policies: B,
    /// Readers in authored order.
    inputs: S,
    /// Active file and dictionary state.
    resources: R,
    /// Lazy sink opened only after the first accepted row.
    writer: W,
    /// Unique-row set and evaluation answer pages.
    scratch: A,
}

impl<I: Instruments> SelectionPathsService<I> {
    /// Retain the selected instrumentation for subsequent loans.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            owner: (),
            policies: (),
            inputs: (),
            resources: (),
            writer: (),
            scratch: (),
        }
    }
}

impl<I: Instruments> SelectionPathsBindingServicePort for SelectionPathsService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Session<'a, O, B, S, W, R>
        =
        SelectionPathsService<&'a I, &'a O, &'a B, &'a [S], &'a mut W, &'a mut R, SelectScratch<'a>>
    where
        Self: 'a,
        O: EvaluationBindingServicePort + GroupWorkerServicePort + 'a,
        B: SelectionBindingServicePort + 'a,
        S: TableRead + 'a,
        W: ProjectionWriterServicePort + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, I: Instruments, T: SelectionPathsBindingServicePort<Kit = I>, O, B, S, W, R>
    From<(
        &'a T,
        &'a O,
        &'a B,
        &'a [S],
        &'a mut R,
        &'a mut W,
        SelectScratch<'a>,
    )>
    for SelectionPathsService<&'a I, &'a O, &'a B, &'a [S], &'a mut W, &'a mut R, SelectScratch<'a>>
where
    O: EvaluationBindingServicePort + GroupWorkerServicePort + 'a,
    B: SelectionBindingServicePort + 'a,
    S: TableRead + 'a,
    W: ProjectionWriterServicePort + 'a,
    R: FileResourcesServicePort + 'a,
{
    fn from(
        (binding, owner, policies, inputs, resources, writer, scratch): (
            &'a T,
            &'a O,
            &'a B,
            &'a [S],
            &'a mut R,
            &'a mut W,
            SelectScratch<'a>,
        ),
    ) -> Self {
        Self {
            kit: binding.observer(),
            owner,
            policies,
            inputs,
            resources,
            writer,
            scratch,
        }
    }
}

impl<'scan, I: Instruments, O, B, S, W, R>
    SelectionPathsService<
        &'scan I,
        &'scan O,
        &'scan B,
        &'scan [S],
        &'scan mut W,
        &'scan mut R,
        SelectScratch<'scan>,
    >
where
    O: EvaluationBindingServicePort + GroupWorkerServicePort,
    B: SelectionBindingServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    /// Open every input reader's cursors without heap allocation for 1..=2 narrow tables.
    fn open_input_cursors(&self) -> Result<OpenedInputs<S::Cursor<'scan>>, OperatorFault> {
        match self.inputs {
            [only] => Ok(OpenedInputs::One([only.table_cursors()?])),
            [left, right] => Ok(OpenedInputs::Two([
                left.table_cursors()?,
                right.table_cursors()?,
            ])),
            many => many
                .iter()
                .map(ColumnAccessServicePort::table_cursors)
                .collect::<Result<Vec<_>, _>>()
                .map(OpenedInputs::Many),
        }
    }

    /// Pair pushdown requires exactly two readers and a reorderable predicate.
    fn pair_inputs(&self, select: &Selection) -> Option<[&'scan S; 2]> {
        let [left, right] = self.inputs else {
            return None;
        };
        (select.plan.fallibility == Fallibility::Pure).then_some([left, right])
    }

    /// Return single-source distinct columns in stack-inline storage when narrow.
    fn unique_columns_for_select(
        &self,
        select: &Selection,
        phase: PairPhase,
    ) -> Result<Option<TableCursors<S::Cursor<'scan>>>, OperatorFault> {
        if self.inputs.len() > 1_usize || select.multiplicity == Multiplicity::All {
            return Ok(None);
        }
        let [source] = self.inputs else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let has_non_file = Self::pair_file_domain(phase) == FileDomain::SingleFileClean
            && select
                .values
                .iter()
                .any(|expr| matches!(expr, Scalar::Column(_, _, kind) if *kind != CellKind::File));
        let mut inline: Option<[S::Cursor<'scan>; INLINE_TABLE_CURSORS]> = None;
        let mut len = 0_usize;
        let mut wide: Option<Vec<S::Cursor<'scan>>> = None;
        for expr in &select.values {
            let Scalar::Column(_, column, kind) = expr else {
                return Err(OperatorFault::ShapeMismatch);
            };
            if has_non_file && *kind == CellKind::File {
                continue;
            }
            let cursor = source.column(*column);
            if let Some(vec) = &mut wide {
                vec.push(cursor);
            } else if let Some(slots) = &mut inline {
                if let Some(slot) = slots.get_mut(len) {
                    *slot = cursor;
                    len += 1_usize;
                } else {
                    let mut vec = Vec::with_capacity(select.values.len());
                    vec.extend_from_slice(slots);
                    vec.push(cursor);
                    wide = Some(vec);
                }
            } else {
                inline = Some([cursor; INLINE_TABLE_CURSORS]);
                len = 1_usize;
            }
        }
        if let Some(vec) = wide {
            Ok(Some(TableCursors::Wide(vec)))
        } else if let Some(slots) = inline {
            Ok(Some(TableCursors::Inline {
                slots,
                len: Count::from(len),
            }))
        } else {
            Ok(Some(TableCursors::Empty))
        }
    }

    /// Map a pair execution phase to its single-file elision domain.
    const fn pair_file_domain(phase: PairPhase) -> FileDomain {
        match phase {
            PairPhase::SingleFileClean => FileDomain::SingleFileClean,
            PairPhase::SingleFile | PairPhase::CrossFile => FileDomain::General,
        }
    }

    /// Execute a two-source `Select` whose output columns are all direct source columns or constants.
    fn run_direct_pair(
        &mut self,
        pair: [&'scan S; 2],
        columns: &[&[S::Cursor<'scan>]],
        direct: &[DirectPairCol<'_, S::Cursor<'scan>>],
        spec: SelectSpec<'_>,
    ) -> Result<BandHandled, OperatorFault> {
        let select = spec.select;
        let writer = &mut *self.writer;
        let mut evaluator = self.owner.evaluation()(self.resources);
        let distinct =
            (select.multiplicity == Multiplicity::Distinct).then(|| self.owner.row_groups());
        let eval = evaluator.row_evaluator()(columns, self.scratch.answers);
        let ctx = PairContext::from((columns, spec));
        let compiler = Compiler::<B, _>::from((self.policies.flat(), columns));
        let (binding, algorithms) = (self.policies.bands(), self.policies.pair_paths());
        let request = BandRequest {
            select,
            probe: &spec.args.probe,
        };
        let proj_src = projection_source(select);
        let cached_dedup = cached_dedup_cols(select, spec.phase);
        let mut fields = Vec::new();
        let mut observed = false;
        let outcome = match distinct {
            None => {
                let emit = |rows, _eval_fn: &mut _| {
                    if !observed {
                        observed = true;
                        let _compiled = compiler.compile_projections(proj_src);
                    }
                    append_direct_pair_row(direct, rows, &mut fields, writer);
                    Ok(())
                };
                let loan = (algorithms, pair.as_slice(), ctx, &compiler, eval, emit);
                let paths = <B::PairPaths as BandPathBindingServicePort>::Paths::from(loan);
                <B::Band as BandBindingServicePort>::Pair::from((binding, paths)).run_pair(request)
            }
            Some(groups) => {
                let seen = &mut *self.scratch.seen;
                let mut active_fallback = None;
                let active = resolve_dedup_cols(
                    cached_dedup,
                    &mut active_fallback,
                    &select.values,
                    spec.phase,
                );
                let reset = OnceCell::new();
                if let [only_col] = active
                    && let Some(&dedup_col) =
                        direct.get(usize::try_from(u32::from(*only_col)).unwrap_or(usize::MAX))
                {
                    let emit = |rows, _eval_fn: &mut _| {
                        let &() = reset.get_or_init(|| groups.reset_distinct(seen));
                        let next =
                            row_number_at(Count::from(fields.first().map_or(0_usize, Vec::len)))?;
                        if groups.first_word(seen, direct_pair_word(dedup_col, rows), next)
                            == Occurrence::Repeated
                        {
                            return Ok(());
                        }
                        if !observed {
                            observed = true;
                            let _compiled = compiler.compile_projections(proj_src);
                        }
                        append_direct_pair_row(direct, rows, &mut fields, writer);
                        Ok(())
                    };
                    let loan = (algorithms, pair.as_slice(), ctx, &compiler, eval, emit);
                    let paths = <B::PairPaths as BandPathBindingServicePort>::Paths::from(loan);
                    <B::Band as BandBindingServicePort>::Pair::from((binding, paths))
                        .run_pair(request)
                } else {
                    let emit = |rows, _eval_fn: &mut _| {
                        let &() = reset.get_or_init(|| groups.reset_distinct(seen));
                        if !observed {
                            observed = true;
                            let _compiled = compiler.compile_projections(proj_src);
                        }
                        let next =
                            row_number_at(Count::from(fields.first().map_or(0_usize, Vec::len)))?;
                        append_direct_pair_row(direct, rows, &mut fields, writer);
                        if groups.first_output_fields(seen, &fields, active, next)
                            == Occurrence::Repeated
                        {
                            pop_last_row(&mut fields);
                        }
                        Ok(())
                    };
                    let loan = (algorithms, pair.as_slice(), ctx, &compiler, eval, emit);
                    let paths = <B::PairPaths as BandPathBindingServicePort>::Paths::from(loan);
                    <B::Band as BandBindingServicePort>::Pair::from((binding, paths))
                        .run_pair(request)
                }
            }
        };
        flush_projected_fields(writer, fields, &outcome);
        outcome
    }
}

/// Borrow column cursor slices from `opened`, keeping 1..=2 inputs stack-inline.
fn borrow_input_slices<'a, C>(
    opened: &'a OpenedInputs<C>,
    inline: &'a mut [&'a [C]; 2],
    wide: &'a mut Vec<&'a [C]>,
) -> &'a [&'a [C]] {
    match opened {
        OpenedInputs::One([first]) => {
            inline[0] = first.as_ref();
            &inline[..1]
        }
        OpenedInputs::Two([first, second]) => {
            inline[0] = first.as_ref();
            inline[1] = second.as_ref();
            &inline[..2]
        }
        OpenedInputs::Many(many) => {
            wide.extend(many.iter().map(AsRef::as_ref));
            wide.as_slice()
        }
    }
}

/// Convert a buffered row count into a checked `RowNumber`.
fn row_number_at(row_index: Count) -> Result<RowNumber, OperatorFault> {
    u32::try_from(usize::from(row_index))
        .map(RowNumber::from)
        .map_err(|_overflow| OperatorFault::ShapeMismatch)
}

/// Discard the last pushed cell from every buffered projection column.
fn pop_last_row<T>(fields: &mut [Vec<T>]) {
    for field in fields {
        let _discarded = field.pop();
    }
}

impl<'scan, I: Instruments, O, B, S, W, R> SelectionPathsServicePort
    for SelectionPathsService<
        &'scan I,
        &'scan O,
        &'scan B,
        &'scan [S],
        &'scan mut W,
        &'scan mut R,
        SelectScratch<'scan>,
    >
where
    O: EvaluationBindingServicePort + GroupWorkerServicePort,
    B: SelectionBindingServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    fn empty_input(&self) -> ScanReadiness {
        self.inputs
            .iter()
            .position(|reader| usize::from(reader.rows()) == 0)
            .map_or(ScanReadiness::Ready, |ordinal| {
                ScanReadiness::Empty(ordinal.into())
            })
    }
    /// Execute a two-source select using sorted-band or pushdown equijoin when eligible.
    fn run_select_pair(&mut self, spec: SelectSpec<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::), stringify!(run_select_pair)).into(),
            || {
                let select = spec.select;
                let Some(pair) = self.pair_inputs(select) else {
                    return Ok(BandHandled::Fallback);
                };
                let (left_cols, right_cols) = (pair[0].table_cursors()?, pair[1].table_cursors()?);
                let columns = [left_cols.as_ref(), right_cols.as_ref()];
                if let Some(direct_cols) =
                    resolve_pair_direct(left_cols.as_ref(), right_cols.as_ref(), select)
                {
                    return self.run_direct_pair(
                        pair,
                        columns.as_slice(),
                        direct_pair_slice(&direct_cols),
                        spec,
                    );
                }
                let width = select.values.len();
                let (mut projections, mut fields) = (None, Vec::new());
                let writer = &mut *self.writer;
                let mut evaluator = self.owner.evaluation()(self.resources);
                let distinct = (select.multiplicity == Multiplicity::Distinct)
                    .then(|| self.owner.row_groups());
                let eval = evaluator.row_evaluator()(&columns, self.scratch.answers);
                let ctx = PairContext::from((columns.as_slice(), spec));
                let compiler = Compiler::<B, _>::from((self.policies.flat(), columns.as_slice()));
                let (binding, algorithms) = (self.policies.bands(), self.policies.pair_paths());
                let request = BandRequest {
                    select,
                    probe: &spec.args.probe,
                };
                let proj_src = projection_source(select);
                let cached_dedup = cached_dedup_cols(select, spec.phase);
                let mut append = |rows: [RowNumber; 2], eval_fn: &mut _, output: &mut Vec<_>| {
                    if width == 0_usize {
                        writer.row(&[]);
                        return Ok(());
                    }
                    let projs =
                        projections.get_or_insert_with(|| compiler.compile_projections(proj_src));
                    ensure_projected_fields(output, writer, width);
                    for (field, proj) in output.iter_mut().zip(projs.iter()) {
                        field.push(compiler.projection()(proj, eval_fn).evaluate(&rows)?);
                    }
                    Ok(())
                };
                let outcome = match distinct {
                    None => {
                        let emit = |rows, eval_fn: &mut _| append(rows, eval_fn, &mut fields);
                        let loan = (algorithms, pair.as_slice(), ctx, &compiler, eval, emit);
                        let paths = <B::PairPaths as BandPathBindingServicePort>::Paths::from(loan);
                        <B::Band as BandBindingServicePort>::Pair::from((binding, paths))
                            .run_pair(request)
                    }
                    Some(groups) => {
                        let seen = &mut *self.scratch.seen;
                        let (mut active_dedup_cols, reset) = (None, OnceCell::new());
                        let mut empty_emit = EmptyEmit::NoneYet;
                        let emit = |rows, eval_fn: &mut _| {
                            if width == 0_usize {
                                if empty_emit == EmptyEmit::Emitted {
                                    return Ok(());
                                }
                                empty_emit = EmptyEmit::Emitted;
                                return append(rows, eval_fn, &mut fields);
                            }
                            let &() = reset.get_or_init(|| groups.reset_distinct(seen));
                            let active = resolve_dedup_cols(
                                cached_dedup,
                                &mut active_dedup_cols,
                                &select.values,
                                spec.phase,
                            );
                            let next = row_number_at(Count::from(
                                fields.first().map_or(0_usize, Vec::len),
                            ))?;
                            append(rows, eval_fn, &mut fields)?;
                            if groups.first_output_fields(seen, &fields, active, next)
                                == Occurrence::Repeated
                            {
                                pop_last_row(&mut fields);
                            }
                            Ok(())
                        };
                        let loan = (algorithms, pair.as_slice(), ctx, &compiler, eval, emit);
                        let paths = <B::PairPaths as BandPathBindingServicePort>::Paths::from(loan);
                        <B::Band as BandBindingServicePort>::Pair::from((binding, paths))
                            .run_pair(request)
                    }
                };
                flush_projected_fields(writer, fields, &outcome);
                outcome
            },
        )
    }

    /// General candidate-scan `Select` loop using stack-inline cursors for 1..=2 inputs.
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        let (select, inputs) = (spec.select, self.inputs);
        let opened = self.open_input_cursors()?;
        let (mut inline_slices, mut wide_slices) = ([&[][..]; 2], Vec::new());
        let columns = borrow_input_slices(&opened, &mut inline_slices, &mut wide_slices);
        let unique = self.unique_columns_for_select(select, spec.phase)?;
        let (resources, writer, scratch) =
            (&mut *self.resources, &mut *self.writer, &mut self.scratch);
        let multi_mode = if inputs.len() > 1_usize {
            select.multiplicity
        } else {
            Multiplicity::All
        };
        let width = select.values.len();
        let (mut projections, mut fields, mut active_dedup_cols) = (None, Vec::new(), None);
        let (reset, mut empty_emit, mut last_hit) =
            (OnceCell::new(), EmptyEmit::NoneYet, RowHit::Miss);
        let compiler = Compiler::<B, _>::from((self.policies.flat(), columns));
        let plan = compiler.plan_select_scan(
            SelectionFilter::from((select, inputs.len().into(), spec.bucketed[0])).0,
        );
        let is_all_candidates = matches!(plan.candidates, Candidates::All);
        let bound = <B::Candidates as CandidateCursorServicePort>::Scan::try_from((
            inputs,
            CandidatePlan {
                candidates: plan.candidates,
                probe: &spec.args.probe,
                reaches: spec.reaches,
                phase: spec.phase,
            },
        ))?;
        let mut scan = SelectedCursor::<B, _>::from((self.policies.candidates(), bound));
        let proj_src = projection_source(select);
        let single_direct = resolve_single_direct(inputs, columns, select, width);
        if let Some((specs, src_cols, row_count)) = single_direct
            && is_all_candidates
            && plan.checks.is_empty()
            && unique.is_none()
        {
            let _compiled = (row_count > 0_usize).then(|| compiler.compile_projections(proj_src));
            return write_single_all_columns(specs, src_cols, row_count, writer);
        }
        let mut evaluator = self.owner.evaluation()(resources);
        let groups = self.owner.row_groups();
        let projected = unique
            .as_ref()
            .map(|keys| <O::Groups as RowGroupsServicePort>::Keys::from((groups, keys.as_ref())));
        let mut eval = evaluator.row_evaluator()(columns, scratch.answers);
        if let Some((specs, src_cols, _)) = single_direct {
            let kept =
                collect_single_direct_rows(&mut scan, &compiler, &plan.checks, &mut eval, |row| {
                    projected.as_ref().map_or(Occurrence::First, |keys| {
                        check_unique_single(keys, groups, &reset, scratch.seen, row)
                    })
                })?;
            let _compiled = (!kept.is_empty()).then(|| compiler.compile_projections(proj_src));
            return write_single_kept_columns(specs, src_cols, &kept, writer);
        }
        let cached_dedup = cached_dedup_cols(select, spec.phase);
        let outcome = (|| -> Result<(), OperatorFault> {
            while let CandidateStep::Tuple(current) = scan.next_candidate(last_hit) {
                if !plan.checks.is_empty()
                    && compiler.predicate()(&plan.checks, &mut eval).evaluate(current)?
                        == FlatVerdict::Fails
                {
                    last_hit = RowHit::Miss;
                    continue;
                }
                last_hit = RowHit::Hit;
                if let Some(keys) = projected.as_ref()
                    && check_unique_row(keys, groups, &reset, scratch.seen, current)?
                        == Occurrence::Repeated
                {
                    continue;
                }
                if width == 0_usize {
                    emit_empty_width(writer, multi_mode, &mut empty_emit);
                    continue;
                }
                let projs =
                    projections.get_or_insert_with(|| compiler.compile_projections(proj_src));
                ensure_projected_fields(&mut fields, writer, width);
                let row_index = fields.first().map_or(0_usize, Vec::len);
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    field.push(compiler.projection()(proj, &mut eval).evaluate(current)?);
                }
                if multi_mode == Multiplicity::Distinct {
                    let &() = reset.get_or_init(|| groups.reset_distinct(scratch.seen));
                    let active = resolve_dedup_cols(
                        cached_dedup,
                        &mut active_dedup_cols,
                        &select.values,
                        spec.phase,
                    );
                    dedup_last_output_row(groups, scratch.seen, &mut fields, active, row_index)?;
                }
            }
            Ok(())
        })();
        flush_projected_fields(writer, fields, &outcome);
        outcome
    }
}

/// Emit a zero-width row, honoring multi-source distinctness.
fn emit_empty_width<W>(writer: &mut W, mode: Multiplicity, empty_emit: &mut EmptyEmit)
where
    W: ProjectionWriterServicePort,
{
    if mode == Multiplicity::All || *empty_emit == EmptyEmit::NoneYet {
        *empty_emit = EmptyEmit::Emitted;
        writer.row(&[]);
    }
}

/// Check single-source uniqueness on `row`, resetting `seen` lazily once.
fn check_unique_single<G, K>(
    keys: &K,
    groups: &G,
    reset: &OnceCell<()>,
    seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
    row: RowNumber,
) -> Occurrence
where
    G: RowGroupsServicePort,
    K: crate::run::concepts::group_keys::interface::GroupKeysServicePort,
{
    let &() = reset.get_or_init(|| groups.reset_distinct(seen));
    keys.first(seen, row)
}

/// Drop the just-appended row from `fields` if its active deduplication key was already seen.
fn dedup_last_output_row<G>(
    groups: &G,
    seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
    fields: &mut [Vec<CellWord>],
    active: &[ColumnNumber],
    row_index: usize,
) -> Result<(), OperatorFault>
where
    G: RowGroupsServicePort,
{
    if groups.first_output_fields(seen, fields, active, row_number_at(Count::from(row_index))?)
        == Occurrence::Repeated
    {
        pop_last_row(fields);
    }
    Ok(())
}

/// Check single-source uniqueness on the current candidate tuple, resetting `seen` lazily once.
fn check_unique_row<G, K>(
    keys: &K,
    groups: &G,
    reset: &OnceCell<()>,
    seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
    current: &[RowNumber],
) -> Result<Occurrence, OperatorFault>
where
    G: RowGroupsServicePort,
    K: crate::run::concepts::group_keys::interface::GroupKeysServicePort,
{
    let &() = reset.get_or_init(|| groups.reset_distinct(seen));
    let [row] = current else {
        return Err(OperatorFault::ShapeMismatch);
    };
    Ok(keys.first(seen, *row))
}

/// Resolve direct single-source projection specs and row count when eligible for column-major writes.
fn resolve_single_direct<'a, S, C>(
    inputs: &[S],
    columns: &[&'a [C]],
    select: &'a Selection,
    width: usize,
) -> Option<(&'a [CompiledProjSpec], &'a [C], usize)>
where
    S: TableRead,
{
    if select.plan.fallibility != Fallibility::Pure {
        return None;
    }
    match (inputs, columns, select.plan.proj_specs.as_ref()) {
        ([only_input], [src_cols], Some(specs))
            if width > 0_usize && all_direct_single_specs(specs.as_ref(), src_cols.len()) =>
        {
            Some((specs.as_ref(), *src_cols, usize::from(only_input.rows())))
        }
        _ => None,
    }
}

/// Collect surviving single-source rows, hoisting predicate evaluation outside the scan loop.
fn collect_single_direct_rows<'a, 'b, Scan, Comp, C, Eval>(
    scan: &mut Scan,
    compiler: &'b Comp,
    checks: &'b crate::kernels::concepts::flat_eval::schema::FlatChecks<'a, C>,
    eval: &mut Eval,
    mut dedup: impl FnMut(RowNumber) -> Occurrence,
) -> Result<Vec<RowNumber>, OperatorFault>
where
    Scan: crate::operator_catalog::concepts::candidate_cursor::interface::CandidateRowsServicePort,
    Comp: crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort<'a, C>,
    C: ryo_table::column_read::interface::ColumnReadServicePort + 'a,
    Eval: FnMut(&Scalar, &[RowNumber]) -> Result<crate::compare::schema::ScalarCell, OperatorFault>,
{
    if checks.is_empty() {
        collect_single_kept_rows(scan, |_| Ok(FlatVerdict::Holds), &mut dedup)
    } else {
        let mut pred = compiler.predicate()(checks, eval);
        collect_single_kept_rows(scan, |rows| pred.evaluate(rows), &mut dedup)
    }
}

/// Lazily borrow `width` output column buffers from `writer` on the first surviving row.
fn ensure_projected_fields<W>(fields: &mut Vec<Vec<CellWord>>, writer: &mut W, width: usize)
where
    W: ProjectionWriterServicePort,
{
    if fields.is_empty() {
        let out = writer.projection();
        fields.extend(std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width));
    }
}

/// Submit accumulated projected columns to `writer`, clearing them on error.
fn flush_projected_fields<T, W>(
    writer: &mut W,
    fields: Vec<Vec<CellWord>>,
    outcome: &Result<T, OperatorFault>,
) where
    W: ProjectionWriterServicePort,
{
    if !fields.is_empty() {
        let out = writer.projection();
        for mut field in fields {
            if outcome.is_err() {
                field.clear();
            }
            TableFillServicePort::column(out, field);
        }
    }
}

/// Collect surviving single-source row ordinals with a hoisted predicate and optional deduplication.
fn collect_single_kept_rows<Scan>(
    scan: &mut Scan,
    mut keep: impl FnMut(&[RowNumber]) -> Result<FlatVerdict, OperatorFault>,
    mut dedup: impl FnMut(RowNumber) -> Occurrence,
) -> Result<Vec<RowNumber>, OperatorFault>
where
    Scan: crate::operator_catalog::concepts::candidate_cursor::interface::CandidateRowsServicePort,
{
    let mut kept = Vec::new();
    let mut last_hit = RowHit::Miss;
    while let CandidateStep::Tuple(current) = scan.next_candidate(last_hit) {
        if keep(current)? == FlatVerdict::Fails {
            last_hit = RowHit::Miss;
            continue;
        }
        last_hit = RowHit::Hit;
        let [row] = current else {
            return Err(OperatorFault::ShapeMismatch);
        };
        if dedup(*row) == Occurrence::First {
            kept.push(*row);
        }
    }
    Ok(kept)
}

/// Check whether every compiled projection spec reads directly from source 0 or a constant word.
fn all_direct_single_specs(specs: &[CompiledProjSpec], col_count: usize) -> bool {
    !specs.is_empty()
        && specs.iter().all(|spec| match *spec {
            CompiledProjSpec::Column { src, col } => {
                usize::from(src) == 0_usize
                    && usize::try_from(u32::from(col)).is_ok_and(|idx| idx < col_count)
            }
            CompiledProjSpec::Value(_) => true,
            CompiledProjSpec::Fallback(_) => false,
        })
}

/// Fill all output columns column-major for a contiguous `0..row_count` single-source projection.
fn write_single_all_columns<C, W>(
    specs: &[CompiledProjSpec],
    src_cols: &[C],
    row_count: usize,
    writer: &mut W,
) -> Result<(), OperatorFault>
where
    C: ryo_table::column_read::interface::ColumnReadServicePort,
    W: ProjectionWriterServicePort,
{
    if row_count == 0_usize {
        return Ok(());
    }
    let out = writer.projection();
    for &spec in specs {
        let mut dst = TableFillServicePort::take(out);
        match spec {
            CompiledProjSpec::Value(word) => dst.resize(row_count, word),
            CompiledProjSpec::Column { col, .. } => {
                let idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
                let Some(cursor) = src_cols.get(idx) else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                match cursor.direct_slice() {
                    DirectSlice::Contiguous(slice) => {
                        dst.extend_from_slice(slice.get(..row_count).unwrap_or(slice));
                    }
                    DirectSlice::Translated => {
                        dst.reserve(row_count);
                        for row in 0..row_count {
                            let row_num = RowNumber::from(
                                u32::try_from(row).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                            );
                            dst.push(cursor.at(row_num));
                        }
                    }
                }
            }
            CompiledProjSpec::Fallback(_) => return Err(OperatorFault::ShapeMismatch),
        }
        TableFillServicePort::column(out, dst);
    }
    Ok(())
}

/// Gather surviving single-source row ordinals column-major into the projection writer.
fn write_single_kept_columns<C, W>(
    specs: &[CompiledProjSpec],
    src_cols: &[C],
    kept: &[RowNumber],
    writer: &mut W,
) -> Result<(), OperatorFault>
where
    C: ryo_table::column_read::interface::ColumnReadServicePort,
    W: ProjectionWriterServicePort,
{
    if kept.is_empty() {
        return Ok(());
    }
    let out = writer.projection();
    for &spec in specs {
        let mut dst = TableFillServicePort::take(out);
        match spec {
            CompiledProjSpec::Value(word) => dst.resize(kept.len(), word),
            CompiledProjSpec::Column { col, .. } => {
                let idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
                let Some(cursor) = src_cols.get(idx) else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                dst.reserve(kept.len());
                match cursor.direct_slice() {
                    DirectSlice::Contiguous(slice) => {
                        for &row in kept {
                            let pos = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
                            dst.push(slice.get(pos).copied().unwrap_or(CellWord::from(u64::MAX)));
                        }
                    }
                    DirectSlice::Translated => {
                        for &row in kept {
                            dst.push(cursor.at(row));
                        }
                    }
                }
            }
            CompiledProjSpec::Fallback(_) => return Err(OperatorFault::ShapeMismatch),
        }
        TableFillServicePort::column(out, dst);
    }
    Ok(())
}
