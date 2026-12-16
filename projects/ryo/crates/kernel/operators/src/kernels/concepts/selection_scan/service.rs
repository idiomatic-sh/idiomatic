//! Evaluate pair and general SELECT plans over the same opened writer and projection state.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::interface::BandServicePort as _;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairContext, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandWorkerServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::flat_eval::schema::{FlatCheck, FlatVerdict};
use crate::kernels::concepts::flat_eval::service as flat_eval;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanInputs, SelectSpec};
use crate::kernels::schema::SelectScratch;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort as _;
use crate::operator_catalog::concepts::candidate_inputs::interface::CandidateInputsServicePort as _;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort;
use crate::operator_catalog::concepts::select_execution::schema::{ColumnPredicate, Conjuncts};
use crate::operator_catalog::concepts::select_execution::schema::{ColumnWordsMatch, Fallibility};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use crate::run::concepts::row_groups::service as groups;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count, RowHit, RowNumber};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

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
            crate::run::concepts::row_groups::service::clear(seen);
        }
    }
}

/// Prepared candidate scan choice and residual compiled checks for a non-band select.
struct SelectScanPlan<'a, C> {
    /// Effective candidate scan (falls back to `Candidates::All` when already bucketed).
    candidates: &'a Candidates,
    /// Compiled residual predicate checks.
    checks: Vec<FlatCheck<'a, C>>,
}

/// Choose effective candidates and compile residual checks, stripping constraints already
/// guaranteed by `select_bucket` or `open_candidates`.
fn plan_select_scan<'a, C>(
    select: &'a Selection,
    input_count: Count,
    bucketed_first: Option<ColumnNumber>,
    columns: &'a [Vec<C>],
) -> SelectScanPlan<'a, C>
where
    C: ColumnRead,
{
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
    let pure = Fallibility::from(&select.condition) == Fallibility::Pure;
    if !matches!(select.condition, Scalar::And(..)) {
        if pure
            && is_single
            && let Some(b_col) = bucketed_first
            && ColumnWordsMatch::from(ColumnPredicate(&select.condition, 0.into(), b_col))
                == ColumnWordsMatch::Matched
        {
            return SelectScanPlan {
                candidates,
                checks: Vec::new(),
            };
        }
        return SelectScanPlan {
            candidates,
            checks: flat_eval::compile_checks(&[&select.condition], columns),
        };
    }
    let Conjuncts(mut conjuncts) = Conjuncts::from(&select.condition);
    if pure
        && is_single
        && let Some(b_col) = bucketed_first
    {
        conjuncts.retain(|conj| {
            ColumnWordsMatch::from(ColumnPredicate(conj, 0.into(), b_col))
                != ColumnWordsMatch::Matched
        });
    }
    SelectScanPlan {
        candidates,
        checks: flat_eval::compile_checks(&conjuncts, columns),
    }
}

/// A single scan borrows all tables and the file's reusable projection buffers.
pub(super) struct SelectionPathsService<'scan, O, S, W, R>
where
    W: ProjectionWriterServicePort,
{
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

impl<'scan, O, S, W, R> SelectionPathsService<'scan, O, S, W, R>
where
    O: FlatEvalServicePort + EvaluationBindingServicePort + BandWorkerServicePort,
    S: TableRead,
    W: ProjectionWriterServicePort,
    R: FileResourcesServicePort,
{
    /// Bind dependencies before candidate selection.
    pub(super) fn new(
        owner: &'scan O,
        inputs: &'scan [S],
        resources: &'scan mut R,
        writer: &'scan mut W,
        scratch: SelectScratch<'scan>,
    ) -> Self {
        Self {
            owner,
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

    /// Return `Repeated` when `unique` columns already saw `current` in this step.
    fn check_unique_repeated<Col>(
        unique: Option<&[Col]>,
        current: &[RowNumber],
        seen_state: &mut SeenState,
        seen: &mut DistinctRows,
    ) -> Result<Occurrence, OperatorFault>
    where
        Col: ColumnRead,
    {
        let Some(keys) = unique else {
            return Ok(Occurrence::First);
        };
        seen_state.ensure_clear(seen);
        let [row] = current else {
            return Err(OperatorFault::ShapeMismatch);
        };
        Ok(groups::first(seen, keys, *row))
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
            .map(ColumnAccessServicePort::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let width = select.values.len();
        let mut projections = None;
        let mut fields = Vec::new();
        let mut active_dedup_cols: Option<ActiveDedupCols> = None;
        let mut seen_cleared = false;
        let mut empty_emit = EmptyEmit::NoneYet;
        let seen = &mut *scratch.seen;
        let answers = &mut *scratch.answers;
        let mut evaluator = self.owner.evaluation(resources);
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
        let outcome = self
            .owner
            .band(pair, ctx, eval, |pair, eval_fn| {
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
                    crate::run::concepts::row_groups::service::clear(seen);
                }
                let projs = projections.get_or_insert_with(|| {
                    self.owner.compile_projections(&select.values, &columns)
                });
                if fields.is_empty() {
                    let out = writer.projection();
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
                    );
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
                let dup = groups::first_output_fields(seen, &fields, active.as_slice(), next_row);
                if dup == Occurrence::Repeated {
                    for field in &mut fields {
                        let _discarded = field.pop();
                    }
                }
                Ok(())
            })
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

impl<O, S, W, R> SelectionPathsServicePort for SelectionPathsService<'_, O, S, W, R>
where
    O: FlatEvalServicePort + EvaluationBindingServicePort + BandWorkerServicePort,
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
        let select = spec.select;
        let inputs = self.inputs;
        if inputs.len() != 2 || Fallibility::from(&select.condition) == Fallibility::Fallible {
            return Ok(BandHandled::Fallback);
        }
        if select.multiplicity == Multiplicity::Distinct {
            return self.run_select_pair_distinct(spec);
        }
        let (resources, writer, scratch) =
            (&mut *self.resources, &mut *self.writer, &mut self.scratch);
        let columns = inputs
            .iter()
            .map(ColumnAccessServicePort::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let width = select.values.len();
        let mut projections = None;
        let mut fields = Vec::new();
        let answers = &mut *scratch.answers;
        let mut evaluator = self.owner.evaluation(resources);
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
        let outcome = self
            .owner
            .band(pair, ctx, eval, |pair, eval_fn| {
                if width == 0 {
                    writer.row(&[]);
                    return Ok(());
                }
                let projs = projections.get_or_insert_with(|| {
                    self.owner.compile_projections(&select.values, &columns)
                });
                if fields.is_empty() {
                    let out = writer.projection();
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
                    );
                }
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    let word = flat_eval::eval_proj(proj, &pair, eval_fn)?;
                    field.push(word);
                }
                Ok(())
            })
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

    /// General candidate-scan `Select` loop used when pair fast paths are ineligible.
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        let select = spec.select;
        let inputs = self.inputs;

        let columns = inputs
            .iter()
            .map(ColumnAccessServicePort::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let unique = self.unique_columns_for_select(select, spec.phase)?;
        let (resources, writer, scratch) =
            (&mut *self.resources, &mut *self.writer, &mut self.scratch);
        let multi_distinct = inputs.len() > 1 && select.multiplicity == Multiplicity::Distinct;

        let width = select.values.len();
        let (mut projections, mut fields, mut active_dedup_cols) = (None, Vec::new(), None);
        let (mut seen_state, mut empty_emit, mut last_hit) =
            (SeenState::Dirty, EmptyEmit::NoneYet, RowHit::Miss);
        let plan = plan_select_scan(select, inputs.len().into(), spec.bucketed[0], &columns);
        let mut scan = inputs.open_candidates_with_reach(
            plan.candidates,
            &spec.args.probe,
            spec.reaches,
            spec.phase,
        )?;
        let mut evaluator = self.owner.evaluation(resources);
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
                    if !multi_distinct || empty_emit == EmptyEmit::NoneYet {
                        empty_emit = EmptyEmit::Emitted;
                        writer.row(&[]);
                    }
                    continue;
                }
                let projs = projections.get_or_insert_with(|| {
                    self.owner.compile_projections(&select.values, &columns)
                });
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
                    if groups::first_output_fields(scratch.seen, &fields, active.as_slice(), next)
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

/// A selection strategy over one set of opened paths.
pub(super) struct SelectionScanService<'a, I, P> {
    /// Recorder selected before the scan opened.
    kit: &'a I,
    /// Paths with shared state and file-local projection.
    paths: P,
}

impl<'a, I: Instruments, P> SelectionScanService<'a, I, P> {
    /// Bind one set of paths for the current file.
    pub(super) const fn new(kit: &'a I, paths: P) -> Self {
        Self { kit, paths }
    }
}

impl<'scan, I: Instruments, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for SelectionScanService<'scan, I, P>
{
    type Kit = I;
    fn observer(&self) -> &'scan I {
        self.kit
    }
    fn empty_input(&self) -> ScanInputs {
        self.paths.empty_input()
    }
    fn scan(mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::scan)).into(), || {
                if self.paths.run_select_pair(spec)? == BandHandled::Handled {
                    return Ok(());
                }
                self.paths.run_select_general(spec)
            })
    }
}
