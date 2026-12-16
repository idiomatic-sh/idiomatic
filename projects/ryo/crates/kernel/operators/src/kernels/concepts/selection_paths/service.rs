//! Evaluate pair and general SELECT plans over the same opened writer and projection state.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::interface::BandServicePort as _;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairContext, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_paths::factory as band_paths;
use crate::kernels::concepts::flat_eval::factory as flat_compiler;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort as _;
use crate::kernels::concepts::flat_eval::schema::FlatVerdict;
use crate::kernels::concepts::flat_eval::service as flat_eval;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanInputs, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::concepts::selection_worker::interface::{
    SeededProjectionServicePort, SelectionPathBindingServicePort,
};
use crate::kernels::concepts::traversal::service::SeededWalk;
use crate::kernels::schema::GraphScratch;
use crate::kernels::schema::SelectScratch;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort as _;
use crate::operator_catalog::concepts::candidate_inputs::interface::CandidateInputsServicePort as _;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count, RowHit, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Pair policy configured for the worker owning this scan.
type PairPolicy<O> =
    <<O as SelectionWorkerServicePort>::Binding as SelectionBindingServicePort>::Band;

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
    fn ensure_clear(&mut self, seen: &mut DistinctRows) {
        if *self == Self::Dirty {
            *self = Self::Cleared;
            seen.clear();
        }
    }
}

/// The worker chosen for every path opened within this kernel invocation.
pub(super) struct SelectionPathsService<'scope, O> {
    /// Retained policies and instruments.
    owner: &'scope O,
}
impl<'scope, O: SelectionWorkerServicePort> SelectionPathsService<'scope, O> {
    /// Retain the chosen worker for every output loan.
    pub(super) const fn new(owner: &'scope O) -> Self {
        Self { owner }
    }
}
impl<O: SelectionWorkerServicePort> SelectionPathBindingServicePort
    for SelectionPathsService<'_, O>
{
    type Seeded<'a, D, C, S>
        = SeededProjection<'a, D, C, S>
    where
        D: TableColumnsServicePort + 'a,
        C: ColumnReadServicePort + 'a,
        S: Tables + 'a;
    type Paths<'a, S, W, R>
        = ProjectionLoan<'a, O::Kit, O, S, W, R>
    where
        Self: 'a,
        S: TableRead + 'a,
        W: ProjectionWriterServicePort + 'a,
        R: FileResourcesServicePort + 'a;
}

/// A single scan borrows all tables and the file's reusable projection buffers.
pub(super) struct ProjectionLoan<'scan, I, O, S, W, R>
where
    W: ProjectionWriterServicePort,
{
    /// Worker recorder used for individual path attempts.
    kit: &'scan I,
    /// Selected projection compiler and scalar evaluator.
    owner: &'scan O,
    /// Readers in authored order.
    inputs: &'scan [S],
    /// Active file and dictionary state.
    resources: &'scan mut R,
    /// Lazy sink opened only after the first accepted row.
    writer: &'scan mut W,
    /// Unique-row set and evaluation answer pages.
    scratch: SelectScratch<'scan>,
}

impl<'a, 'scope, O, S, W, R>
    From<(
        &'a SelectionPathsService<'scope, O>,
        &'a [S],
        &'a mut R,
        &'a mut W,
        SelectScratch<'a>,
    )> for ProjectionLoan<'a, O::Kit, O, S, W, R>
where
    O: ObservationServicePort
        + EvaluationBindingServicePort
        + SelectionWorkerServicePort
        + GroupWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    fn from(
        (owner, inputs, resources, writer, scratch): (
            &'a SelectionPathsService<'scope, O>,
            &'a [S],
            &'a mut R,
            &'a mut W,
            SelectScratch<'a>,
        ),
    ) -> Self {
        let owner = owner.owner;
        Self {
            kit: owner.operation_observer(),
            owner,
            inputs,
            resources,
            writer,
            scratch,
        }
    }
}

impl<'scan, I: Instruments, O, S, W, R> ProjectionLoan<'scan, I, O, S, W, R>
where
    O: EvaluationBindingServicePort + SelectionWorkerServicePort + GroupWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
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
        let mut seen_cleared = false;
        let mut empty_emit = EmptyEmit::NoneYet;
        let seen = &mut *scratch.seen;
        let answers = &mut *scratch.answers;
        let mut evaluator = self.owner.evaluation()(resources);
        let groups = self.owner.row_groups();
        let eval = |term: &Scalar, rows: &[RowNumber]| {
            evaluator.evaluate_row(term, &columns, rows, answers)
        };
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
        let compiler = flat_compiler::new(self.kit, &columns);
        let paths = band_paths::new(self.kit, pair, ctx, &compiler, eval, |pair, eval_fn| {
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
                seen.clear();
            }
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
                let word = flat_eval::eval_proj(proj, &pair, eval_fn)?;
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

impl<I: Instruments, O, S, W, R> SelectionPathsServicePort for ProjectionLoan<'_, I, O, S, W, R>
where
    O: EvaluationBindingServicePort + SelectionWorkerServicePort + GroupWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    fn empty_input(&self) -> ScanInputs {
        self.inputs
            .iter()
            .position(|reader| usize::from(reader.rows()) == 0)
            .map_or(ScanInputs::Ready, |ordinal| {
                ScanInputs::Empty(ordinal.into())
            })
    }
    /// Execute a two-source select using sorted-band or pushdown equijoin when eligible.
    fn run_select_pair(&mut self, spec: SelectSpec<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::run_select_pair)).into(),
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
                let eval = |term: &Scalar, rows: &[RowNumber]| {
                    evaluator.evaluate_row(term, &columns, rows, answers)
                };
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
                let compiler = flat_compiler::new(self.kit, &columns);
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
                            let word = flat_eval::eval_proj(proj, &pair, eval_fn)?;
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
        let (mut seen_state, mut empty_emit, mut last_hit) =
            (SeenState::Dirty, EmptyEmit::NoneYet, RowHit::Miss);
        let compiler = flat_compiler::new(self.kit, &columns);
        let plan = compiler.plan_select_scan(select, inputs.len().into(), spec.bucketed[0]);
        let bound = inputs.open_candidates_with_reach(
            plan.candidates,
            &spec.args.probe,
            spec.reaches,
            spec.phase,
        )?;
        let mut scan =
            crate::operator_catalog::concepts::candidate_cursor::factory::new(self.kit, bound);
        let mut evaluator = self.owner.evaluation()(resources);
        let groups = self.owner.row_groups();
        let projected = unique
            .as_deref()
            .map(|keys| <O::Groups as RowGroupsServicePort>::Keys::from((groups, keys)));
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            evaluator.evaluate_row(term, &columns, rows, scratch.answers)
        };
        let outcome = (|| -> Result<(), OperatorFault> {
            while let Some(current) = scan.next_candidate(last_hit)? {
                if !plan.checks.is_empty()
                    && flat_eval::eval_checks(&plan.checks, current, &mut eval)?
                        == FlatVerdict::Fails
                {
                    last_hit = RowHit::Miss;
                    continue;
                }
                last_hit = RowHit::Hit;
                if let Some(keys) = projected.as_ref() {
                    seen_state.ensure_clear(scratch.seen);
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
                    field.push(flat_eval::eval_proj(proj, current, &mut eval)?);
                }
                if multi_distinct {
                    seen_state.ensure_clear(scratch.seen);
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
/// Read from the current driver row or the closure endpoints already in the traversal.
enum ProjectedValue<C> {
    /// Borrowed once for the output column.
    Driver(C),
    /// The requested closure root.
    Origin,
    /// An endpoint discovered by the traversal.
    Destination,
}

/// Exclusive graph and output loan for one seeded selection.
pub(super) struct SeededProjection<'a, D, C, S: Tables> {
    /// Already opened driver.
    driver: &'a D,
    /// Indexed edges for all rows.
    columns: &'a GraphColumns<C>,
    /// Shared index and traversal cache.
    scratch: &'a mut GraphScratch,
    /// Reclaims the writer on failure.
    store: &'a mut S,
    /// Output opened by the caller.
    writer: S::Writer,
}

impl<'a, D, C, S: Tables>
    From<(
        &'a D,
        &'a GraphColumns<C>,
        &'a mut GraphScratch,
        &'a mut S,
        S::Writer,
    )> for SeededProjection<'a, D, C, S>
{
    fn from(
        (driver, columns, scratch, store, writer): (
            &'a D,
            &'a GraphColumns<C>,
            &'a mut GraphScratch,
            &'a mut S,
            S::Writer,
        ),
    ) -> Self {
        Self {
            driver,
            columns,
            scratch,
            store,
            writer,
        }
    }
}

impl<D: TableColumnsServicePort, C: ColumnReadServicePort, S: Tables> SeededProjectionServicePort
    for SeededProjection<'_, D, C, S>
{
    type Table = S::Table;
    fn project_seed(self, projection: &SeedProjection<'_>) -> Result<Self::Table, OperatorFault> {
        let Self {
            driver,
            columns,
            scratch,
            store,
            mut writer,
        } = self;
        let bind_column = |term: ProjectedColumn| {
            if usize::from(term.source) == 0 {
                ProjectedValue::Driver(driver.column(term.column))
            } else if u32::from(term.column) == 0 {
                ProjectedValue::Origin
            } else {
                ProjectedValue::Destination
            }
        };
        let mut fields = projection
            .terms
            .iter()
            .filter_map(Option::<ProjectedColumn>::from)
            .map(|term| (writer.take(), bind_column(term)))
            .collect::<Vec<_>>();
        let keys = driver.column(projection.key);
        let residuals = projection.residual.map(|column| driver.column(column));
        let walked = (|| {
            for number in RowNumbers::try_from(driver.rows())? {
                let origin = keys.at(number);
                if u64::from(origin) == u64::MAX {
                    continue;
                }
                let residual = residuals.as_ref().map(|cursor| cursor.at(number));
                SeededWalk::new(&mut *scratch, columns, |reached| {
                    if residual.is_some_and(|key| key != reached || u64::from(key) == u64::MAX) {
                        return;
                    }
                    if fields.is_empty() {
                        writer.row(&[]);
                    }
                    for (field, source) in &mut fields {
                        let word = match source {
                            ProjectedValue::Driver(cursor) => cursor.at(number),
                            ProjectedValue::Origin => origin,
                            ProjectedValue::Destination => reached,
                        };
                        field.push(word);
                    }
                })
                .reachable_from(&[], origin)?;
            }
            Ok(())
        })();
        for (field, _) in fields {
            TableFillServicePort::column(&mut writer, field);
        }
        let table = writer.finish();
        match walked {
            Ok(()) => Ok(table),
            Err(fault) => {
                store.release(table);
                Err(fault)
            }
        }
    }
}
