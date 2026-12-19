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
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateRowsServicePort as _;
use crate::operator_catalog::concepts::candidate_cursor::schema::{CandidatePlan, CandidateStep};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort;
use crate::operator_catalog::collections::operators::select::types::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::Occurrence;
use instrumentation::Instruments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count, RowHit, RowNumber};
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
                    if output.is_empty() {
                        let out = writer.projection();
                        output.resize_with(width, || TableFillServicePort::take(out));
                    }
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
                            let next =
                                row_number_at(Count::from(fields.first().map_or(0_usize, Vec::len)))?;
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
                if !fields.is_empty() {
                    let out = writer.projection();
                    for mut field in fields {
                        if outcome.is_err() {
                            field.clear();
                        }
                        TableFillServicePort::column(out, field);
                    }
                }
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
        let multi_distinct = inputs.len() > 1_usize && select.multiplicity == Multiplicity::Distinct;
        let width = select.values.len();
        let (mut projections, mut fields, mut active_dedup_cols) = (None, Vec::new(), None);
        let (reset, mut empty_emit, mut last_hit) = (OnceCell::new(), EmptyEmit::NoneYet, RowHit::Miss);
        let compiler = Compiler::<B, _>::from((self.policies.flat(), columns));
        let plan = compiler.plan_select_scan(
            SelectionFilter::from((select, inputs.len().into(), spec.bucketed[0])).0,
        );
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
        let mut evaluator = self.owner.evaluation()(resources);
        let groups = self.owner.row_groups();
        let projected = unique
            .as_ref()
            .map(|keys| <O::Groups as RowGroupsServicePort>::Keys::from((groups, keys.as_ref())));
        let mut eval = evaluator.row_evaluator()(columns, scratch.answers);
        let (cached_dedup, proj_src) = (cached_dedup_cols(select, spec.phase), projection_source(select));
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
                if let Some(keys) = projected.as_ref() {
                    let &() = reset.get_or_init(|| groups.reset_distinct(scratch.seen));
                    let [row] = current else {
                        return Err(OperatorFault::ShapeMismatch);
                    };
                    if keys.first(scratch.seen, *row) == Occurrence::Repeated {
                        continue;
                    }
                }
                if width == 0_usize {
                    if !multi_distinct || empty_emit == EmptyEmit::NoneYet {
                        empty_emit = EmptyEmit::Emitted;
                        writer.row(&[]);
                    }
                    continue;
                }
                let projs = projections.get_or_insert_with(|| compiler.compile_projections(proj_src));
                if fields.is_empty() {
                    let out = writer.projection();
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
                    );
                }
                let row_index = fields.first().map_or(0_usize, Vec::len);
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    field.push(compiler.projection()(proj, &mut eval).evaluate(current)?);
                }
                if multi_distinct {
                    let &() = reset.get_or_init(|| groups.reset_distinct(scratch.seen));
                    let active = resolve_dedup_cols(
                        cached_dedup,
                        &mut active_dedup_cols,
                        &select.values,
                        spec.phase,
                    );
                    if groups.first_output_fields(
                        scratch.seen,
                        &fields,
                        active,
                        row_number_at(Count::from(row_index))?,
                    ) == Occurrence::Repeated
                    {
                        pop_last_row(&mut fields);
                    }
                }
            }
            Ok(())
        })();
        if !fields.is_empty() {
            let out = writer.projection();
            for mut field in fields {
                if outcome.is_err() {
                    field.clear();
                }
                TableFillServicePort::column(out, field);
            }
        }
        outcome
    }
}
