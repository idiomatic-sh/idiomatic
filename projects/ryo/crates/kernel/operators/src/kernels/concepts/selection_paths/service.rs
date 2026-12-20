//! Evaluate pair and general SELECT plans over the same opened writer and projection state.
use super::interface::SelectionPathsServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::types::{Scalar, SourceColumns};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::interface::BandServicePort as _;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::band_paths::types::PairContext;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort as _;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::flat_eval::schema::{EmptySymbols, FlatVerdict, SelectionFilter};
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
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::Occurrence;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowHit, RowNumber};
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
    /// Pair pushdown requires exactly two readers and a reorderable predicate.
    fn pair_inputs(&self, condition: &Scalar) -> Option<[&'scan S; 2]> {
        let [left, right] = self.inputs else {
            return None;
        };
        (Fallibility::from(condition) == Fallibility::Pure).then_some([left, right])
    }

    /// Open each source's cursors in the same order for both selection paths.
    fn input_columns(&self) -> Result<Vec<SourceColumns<S::Cursor<'scan>>>, OperatorFault> {
        self.inputs
            .iter()
            .map(|reader| {
                reader
                    .all_columns()
                    .map(|cols| SourceColumns(Vec::from(cols)))
            })
            .collect()
    }

    /// Resolve the active dictionary's ordinary `""` and reserved empty absent-word IDs.
    fn empty_symbols(&self) -> EmptySymbols {
        let ordinary = match self.resources.find_word(TextBytes::from(&[][..])) {
            TextLookup::Found(id) => Some(CellWord::from(u64::from(u32::from(id)))),
            TextLookup::Missing => None,
        };
        let words = self.resources.words();
        let count = u64::from(TextCount::from(words));
        let absent_id = self.resources.absent_word();
        let absent = (u64::from(u32::from(absent_id)) < count
            && <&[u8]>::from(TextBytes::from(&words[absent_id])).is_empty())
        .then(|| CellWord::from(u64::from(u32::from(absent_id))));
        match (ordinary, absent) {
            (Some(ordinary), Some(absent)) if ordinary != absent => {
                EmptySymbols::Pair { ordinary, absent }
            }
            (Some(word), _) | (None, Some(word)) => EmptySymbols::Single(word),
            (None, None) => EmptySymbols::None,
        }
    }

    /// Return single-source distinct columns when `select` does not need multi-source deduplication.
    fn unique_columns_for_select(
        &self,
        select: &Selection,
        phase: PairPhase,
    ) -> Result<Option<Vec<S::Cursor<'scan>>>, OperatorFault> {
        if self.inputs.len() > 1 || select.multiplicity == Multiplicity::All {
            return Ok(None);
        }
        let [source] = self.inputs else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let has_non_file = Self::pair_file_domain(phase) == FileDomain::SingleFileClean
            && select
                .values
                .iter()
                .any(|expr| matches!(expr,Scalar::Column(_, _, kind) if *kind != CellKind::File));
        let mut cursors = Vec::with_capacity(select.values.len());
        for expr in &select.values {
            let Scalar::Column(_, column, kind) = expr else {
                return Err(OperatorFault::ShapeMismatch);
            };
            if has_non_file && *kind == CellKind::File {
                continue;
            }
            cursors.push(source.column(*column));
        }
        Ok(Some(cursors))
    }

    /// Map a pair execution phase to its single-file elision domain.
    const fn pair_file_domain(phase: PairPhase) -> FileDomain {
        match phase {
            PairPhase::SingleFileClean => FileDomain::SingleFileClean,
            PairPhase::SingleFile | PairPhase::CrossFile => FileDomain::General,
        }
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
                let Some(pair) = self.pair_inputs(&select.condition) else {
                    return Ok(BandHandled::Fallback);
                };
                let columns = self.input_columns()?;
                let width = select.values.len();
                let (mut projections, mut fields) = (None, Vec::new());
                let empty = self.empty_symbols();
                let writer = &mut *self.writer;
                let mut evaluator = self.owner.evaluation()(self.resources);
                let distinct = (select.multiplicity == Multiplicity::Distinct)
                    .then(|| self.owner.row_groups());
                let eval = evaluator.row_evaluator()(&columns, self.scratch.answers);
                let ctx = PairContext::from((columns.as_slice(), spec, empty));
                let compiler = Compiler::<B, _>::from((self.policies.flat(), columns.as_slice()));
                let binding = self.policies.bands();
                let algorithms = self.policies.pair_paths();
                let request = BandRequest {
                    select,
                    probe: &spec.args.probe,
                };
                let mut append = |rows: [RowNumber; 2], eval_fn: &mut _, output: &mut Vec<_>| {
                    if width == 0 {
                        writer.row(&[]);
                        return Ok(());
                    }
                    let projs = projections
                        .get_or_insert_with(|| compiler.compile_projections(&select.values));
                    if output.is_empty() {
                        let out = writer.projection();
                        output.resize_with(width, || TableFillServicePort::take(out));
                    }
                    for (field, proj) in output.iter_mut().zip(projs.iter()) {
                        field
                            .0
                            .push(compiler.projection()(proj, eval_fn).evaluate(&rows)?);
                    }
                    Ok(())
                };
                // Dispatch once so scans retaining every row have no per-pair deduplication branch.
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
                        let mut active_dedup_cols = None;
                        let mut empty_emit = EmptyEmit::NoneYet;
                        let emit = |rows, eval_fn: &mut _| {
                            if width == 0 {
                                if empty_emit == EmptyEmit::Emitted {
                                    return Ok(());
                                }
                                empty_emit = EmptyEmit::Emitted;
                                return append(rows, eval_fn, &mut fields);
                            }
                            let active = active_dedup_cols.get_or_insert_with(|| {
                                groups.reset_distinct(seen);
                                ActiveDedupCols::collect(&select.values, spec.phase)
                            });
                            let row_index = fields.first().map_or(0_usize, |col| col.0.len());
                            append(rows, eval_fn, &mut fields)?;
                            let next = RowNumber::from(
                                u32::try_from(row_index)
                                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                            );
                            if groups.first_output_fields(seen, &fields, active.as_slice(), next)
                                == Occurrence::Repeated
                            {
                                for field in &mut fields {
                                    let _discarded = field.0.pop();
                                }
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
                            field.0.clear();
                        }
                        TableFillServicePort::column(out, field);
                    }
                }
                outcome
            },
        )
    }

    /// General candidate-scan `Select` loop used when pair fast paths are ineligible.
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        let select = spec.select;
        let inputs = self.inputs;

        let columns = self.input_columns()?;
        let unique = self.unique_columns_for_select(select, spec.phase)?;
        let empty = self.empty_symbols();
        let (resources, writer, scratch) =
            (&mut *self.resources, &mut *self.writer, &mut self.scratch);
        let multi_distinct = inputs.len() > 1 && select.multiplicity == Multiplicity::Distinct;

        let width = select.values.len();
        let (mut projections, mut fields, mut active_dedup_cols) = (None, Vec::new(), None);
        let reset = OnceCell::new();
        let (mut empty_emit, mut last_hit) = (EmptyEmit::NoneYet, RowHit::Miss);
        let compiler = Compiler::<B, _>::from((self.policies.flat(), columns.as_slice()));
        let filter =
            SelectionFilter::from((select, inputs.len().into(), spec.bucketed[0], empty)).0;
        let plan = compiler.plan_select_scan(filter);
        let request = CandidatePlan {
            candidates: plan.candidates,
            probe: &spec.args.probe,
            reaches: spec.reaches,
            phase: spec.phase,
        };
        let bound =
            <B::Candidates as CandidateCursorServicePort>::Scan::try_from((inputs, request))?;
        let mut scan = SelectedCursor::<B, _>::from((self.policies.candidates(), bound));
        let mut evaluator = self.owner.evaluation()(resources);
        let groups = self.owner.row_groups();
        let projected = unique
            .as_deref()
            .map(|keys| <O::Groups as RowGroupsServicePort>::Keys::from((groups, keys)));
        let mut eval = evaluator.row_evaluator()(&columns, scratch.answers);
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
                if width == 0 {
                    if !multi_distinct || empty_emit == EmptyEmit::NoneYet {
                        empty_emit = EmptyEmit::Emitted;
                        writer.row(&[]);
                    }
                    continue;
                }
                let projs =
                    projections.get_or_insert_with(|| compiler.compile_projections(&select.values));
                if fields.is_empty() {
                    let out = writer.projection();
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
                    );
                }
                let row_index = fields.first().map_or(0_usize, |col| col.0.len());
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    field
                        .0
                        .push(compiler.projection()(proj, &mut eval).evaluate(current)?);
                }
                if multi_distinct {
                    let &() = reset.get_or_init(|| groups.reset_distinct(scratch.seen));
                    let active = active_dedup_cols.get_or_insert_with(|| {
                        ActiveDedupCols::collect(&select.values, spec.phase)
                    });
                    let next = RowNumber::from(
                        u32::try_from(row_index).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    if groups.first_output_fields(scratch.seen, &fields, active.as_slice(), next)
                        == Occurrence::Repeated
                    {
                        for field in &mut fields {
                            let _discarded = field.0.pop();
                        }
                    }
                }
            }
            Ok(())
        })();
        if !fields.is_empty() {
            let out = writer.projection();
            for mut field in fields {
                if outcome.is_err() {
                    field.0.clear();
                }
                TableFillServicePort::column(out, field);
            }
        }
        outcome
    }
}
