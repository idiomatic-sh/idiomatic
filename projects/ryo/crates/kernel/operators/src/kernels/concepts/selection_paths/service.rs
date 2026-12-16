//! Evaluate pair and general SELECT plans over the same opened writer and projection state.
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::interface::BandServicePort as _;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairContext, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_paths::factory as band_paths;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort as _;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::flat_eval::schema::{FlatVerdict, ScanFilter};
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::schema::SelectScratch;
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
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count, RowHit, RowNumber};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::cell::OnceCell;

/// Pair policy configured for the worker owning this scan.
type PairPolicy<O> =
    <<O as SelectionWorkerServicePort>::Binding as SelectionBindingServicePort>::Band;

/// Compiler selected for both paired and general scans.
type CompilerPolicy<O> =
    <<O as SelectionWorkerServicePort>::Binding as SelectionBindingServicePort>::Flat;
/// Candidate policy selected for general scans.
type CursorPolicy<O> =
    <<O as SelectionWorkerServicePort>::Binding as SelectionBindingServicePort>::Candidates;

/// Scan-scoped compiler borrowing the worker and the current columns.
type Compiler<'a, O, C> = <CompilerPolicy<O> as FlatEvalServicePort>::Compiler<'a, C>;
/// Scan-scoped cursor over the validated candidate path.
type SelectedCursor<'a, O, S> =
    <CursorPolicy<O> as CandidateCursorServicePort>::CandidateCursor<'a, S>;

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

/// A single scan borrows all tables and the file's reusable projection buffers.
pub(super) struct SelectionPathsService<'scan, I, O, S, W, R>
where
    O: SelectionWorkerServicePort,
    W: ProjectionWriterServicePort,
{
    /// Worker recorder used for individual path attempts.
    kit: &'scan I,
    /// Selected projection compiler and scalar evaluator.
    owner: &'scan O,
    /// The same selection used to open this scan.
    policies: &'scan O::Binding,
    /// Readers in authored order.
    inputs: &'scan [S],
    /// Active file and dictionary state.
    resources: &'scan mut R,
    /// Lazy sink opened only after the first accepted row.
    writer: &'scan mut W,
    /// Unique-row set and evaluation answer pages.
    scratch: SelectScratch<'scan>,
}

impl<'scan, I: Instruments, O, S, W, R> SelectionPathsService<'scan, I, O, S, W, R>
where
    O: SelectionWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    /// Borrow the selected worker for the lifetime of its active projection.
    pub(super) const fn new(
        kit: &'scan I,
        owner: &'scan O,
        policies: &'scan O::Binding,
        inputs: &'scan [S],
        resources: &'scan mut R,
        writer: &'scan mut W,
        scratch: SelectScratch<'scan>,
    ) -> Self {
        Self {
            kit,
            owner,
            policies,
            inputs,
            resources,
            writer,
            scratch,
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

    /// Execute a distinct two-source select using sorted-band or pushdown equijoin.
    #[inline(never)]
    fn run_select_pair_distinct(
        &mut self,
        spec: SelectSpec<'_>,
    ) -> Result<BandHandled, OperatorFault> {
        let select = spec.select;
        let inputs = self.inputs;
        let (resources, writer, scratch) =
            (&mut *self.resources, &mut *self.writer, &mut self.scratch);
        let columns = inputs
            .iter()
            .map(|reader| reader.all_columns().map(Vec::from))
            .collect::<Result<Vec<_>, _>>()?;
        let width = select.values.len();
        let mut projections = None;
        let mut fields = Vec::new();
        let mut active_dedup_cols: Option<ActiveDedupCols> = None;
        let reset = OnceCell::new();
        let mut empty_emit = EmptyEmit::NoneYet;
        let seen = &mut *scratch.seen;
        let answers = &mut *scratch.answers;
        let mut evaluator = self.owner.evaluation()(resources);
        let groups = self.owner.row_groups();
        let eval = evaluator.row_evaluator()(&columns, answers);
        let ctx = PairContext {
            columns: &columns,
            bucketed: spec.bucketed,
            phase: spec.phase,
            reaches: spec.reaches,
        };
        let pair = match inputs {
            [left, right] => Some([left, right]),
            _ => None,
        };
        let policies = self.policies;
        let compiler = Compiler::<O, _>::from((policies.flat(), columns.as_slice()));
        let paths = band_paths::new(self.kit, pair, ctx, &compiler, eval, |pair, eval_fn| {
            if width == 0 {
                if empty_emit == EmptyEmit::Emitted {
                    return Ok(());
                }
                empty_emit = EmptyEmit::Emitted;
                writer.row(&[]);
                return Ok(());
            }
            let &() = reset.get_or_init(|| groups.reset_distinct(seen));
            let projs =
                projections.get_or_insert_with(|| compiler.compile_projections(&select.values));
            if fields.is_empty() {
                let out = writer.projection();
                fields
                    .extend(std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width));
            }
            let active = active_dedup_cols
                .get_or_insert_with(|| ActiveDedupCols::collect(&select.values, spec.phase));
            let row_index = fields.first().map_or(0_usize, Vec::len);
            for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                let word = compiler.projection()(proj, eval_fn).evaluate(&pair)?;
                field.push(word);
            }
            let next_row = RowNumber::from(
                u32::try_from(row_index).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
            );
            let dup = groups.first_output_fields(seen, &fields, active.as_slice(), next_row);
            if dup == Occurrence::Repeated {
                for field in &mut fields {
                    let _discarded = field.pop();
                }
            }
            Ok(())
        });
        let binding = self.owner.selection().bands();
        let outcome = <PairPolicy<O> as BandBindingServicePort>::Pair::from((binding, paths))
            .run_pair(BandRequest {
                select,
                probe: &spec.args.probe,
            });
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

impl<I: Instruments, O, S, W, R> SelectionPathsServicePort
    for SelectionPathsService<'_, I, O, S, W, R>
where
    O: SelectionWorkerServicePort,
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
                let inputs = self.inputs;
                if inputs.len() != 2
                    || Fallibility::from(&select.condition) == Fallibility::Fallible
                {
                    return Ok(BandHandled::Fallback);
                }
                if select.multiplicity == Multiplicity::Distinct {
                    return self.run_select_pair_distinct(spec);
                }
                let (resources, writer, scratch) =
                    (&mut *self.resources, &mut *self.writer, &mut self.scratch);
                let columns = inputs
                    .iter()
                    .map(|reader| reader.all_columns().map(Vec::from))
                    .collect::<Result<Vec<_>, _>>()?;
                let width = select.values.len();
                let mut projections = None;
                let mut fields = Vec::new();
                let answers = &mut *scratch.answers;
                let mut evaluator = self.owner.evaluation()(resources);
                let eval = evaluator.row_evaluator()(&columns, answers);
                let ctx = PairContext {
                    columns: &columns,
                    bucketed: spec.bucketed,
                    phase: spec.phase,
                    reaches: spec.reaches,
                };
                let pair = match inputs {
                    [left, right] => Some([left, right]),
                    _ => None,
                };
                let policies = self.policies;
                let compiler = Compiler::<O, _>::from((policies.flat(), columns.as_slice()));
                let paths =
                    band_paths::new(self.kit, pair, ctx, &compiler, eval, |pair, eval_fn| {
                        if width == 0 {
                            writer.row(&[]);
                            return Ok(());
                        }
                        let projs = projections
                            .get_or_insert_with(|| compiler.compile_projections(&select.values));
                        if fields.is_empty() {
                            let out = writer.projection();
                            fields.extend(
                                std::iter::repeat_with(|| TableFillServicePort::take(out))
                                    .take(width),
                            );
                        }
                        for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                            let word = compiler.projection()(proj, eval_fn).evaluate(&pair)?;
                            field.push(word);
                        }
                        Ok(())
                    });
                let binding = self.owner.selection().bands();
                let outcome =
                    <PairPolicy<O> as BandBindingServicePort>::Pair::from((binding, paths))
                        .run_pair(BandRequest {
                            select,
                            probe: &spec.args.probe,
                        });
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

    /// General candidate-scan `Select` loop used when pair fast paths are ineligible.
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        let select = spec.select;
        let inputs = self.inputs;

        let columns = inputs
            .iter()
            .map(|reader| reader.all_columns().map(Vec::from))
            .collect::<Result<Vec<_>, _>>()?;
        let unique = self.unique_columns_for_select(select, spec.phase)?;
        let (resources, writer, scratch) =
            (&mut *self.resources, &mut *self.writer, &mut self.scratch);
        let multi_distinct = inputs.len() > 1 && select.multiplicity == Multiplicity::Distinct;

        let width = select.values.len();
        let (mut projections, mut fields, mut active_dedup_cols) = (None, Vec::new(), None);
        let reset = OnceCell::new();
        let (mut empty_emit, mut last_hit) = (EmptyEmit::NoneYet, RowHit::Miss);
        let policies = self.policies;
        let compiler = Compiler::<O, _>::from((policies.flat(), columns.as_slice()));
        let filter = ScanFilter::from((select, inputs.len().into(), spec.bucketed[0]));
        let plan = compiler.plan_select_scan(filter);
        let request = CandidatePlan {
            candidates: plan.candidates,
            probe: &spec.args.probe,
            reaches: spec.reaches,
            phase: spec.phase,
        };
        let bound =
            <CursorPolicy<O> as CandidateCursorServicePort>::Scan::try_from((inputs, request))?;
        let mut scan = SelectedCursor::<O, _>::from((policies.candidates(), bound));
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
                let row_index = fields.first().map_or(0_usize, Vec::len);
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    field.push(compiler.projection()(proj, &mut eval).evaluate(current)?);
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
                            let _discarded = field.pop();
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
                    field.clear();
                }
                TableFillServicePort::column(out, field);
            }
        }
        outcome
    }
}
