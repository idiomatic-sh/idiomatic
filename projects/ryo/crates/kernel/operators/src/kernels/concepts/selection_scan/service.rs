//! Evaluate pair and general SELECT plans over the same opened writer and projection state.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::interface::BandServicePort as _;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort as _;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort as _;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::schema::SelectScratch;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::select_execution::service::{
    next_candidate, open_candidates_with_reach,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::resources::service::first_output_fields;

use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use crate::kernels::concepts::select::service as select_kernel;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::select::types::Selection;

use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::types::{RowHit, RowNumber},
};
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
        cols: [ryo_table::table::schema::ColumnNumber; 4],
        /// Number of populated entries in `cols` (`0..=4`).
        len: ryo_table::table::types::Count,
    },
    /// Heap fallback for projections wider than four non-elided columns.
    Spilled(Vec<ryo_table::table::schema::ColumnNumber>),
}

impl ActiveDedupCols {
    /// Collect output column ordinals for deduplication, eliding `CellKind::File` when `elide_file`.
    fn collect(
        values: &[Scalar],
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Self {
        let elide_file =
            phase == crate::kernels::concepts::band::schema::PairPhase::SingleFileClean;
        let mut inline = [ryo_table::table::schema::ColumnNumber::from(0_u32); 4];
        let mut len = 0_usize;
        let mut spilled: Option<Vec<ryo_table::table::schema::ColumnNumber>> = None;
        for (idx, expr) in values.iter().enumerate() {
            let Ok(col_u32) = u32::try_from(idx) else {
                continue;
            };
            let is_file = matches!(
                expr,
                Scalar::Column(_, _, ryo_table::table::types::CellKind::File)
            );
            if elide_file && is_file {
                continue;
            }
            let col = ryo_table::table::schema::ColumnNumber::from(col_u32);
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
                len: ryo_table::table::types::Count::from(len),
            }
        }
    }

    /// Borrow the active column ordinals as a contiguous slice.
    fn as_slice(&self) -> &[ryo_table::table::schema::ColumnNumber] {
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
    fn ensure_clear(&mut self, seen: &mut crate::run::concepts::row_groups::schema::DistinctRows) {
        if *self == Self::Dirty {
            *self = Self::Cleared;
            crate::run::concepts::resources::service::clear(seen);
        }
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
    input_count: ryo_table::table::types::Count,
    bucketed_first: Option<ryo_table::table::schema::ColumnNumber>,
    columns: &'a [Vec<C>],
) -> SelectScanPlan<'a, C>
where
    C: ColumnRead,
{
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
    let pure = has_fallible(&select.condition) == Fallibility::Pure;
    if !matches!(select.condition, Scalar::And(..)) {
        if pure
            && is_single
            && let Some(b_col) = bucketed_first
            && column_symbol_constraint(&select.condition, 0.into(), b_col)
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
        checks: compile_checks(&conjuncts, columns),
    }
}

/// A single scan borrows all tables and the file's reusable projection buffers.
pub(super) struct SelectionScanService<'scan, I, O, S, W, R>
where
    I: instrumentation::Instruments,
    O: ObservationServicePort<Kit = I>,
    W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort
        + TableFillServicePort,
{
    /// Recorder inherited by the nested band worker.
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
impl<'scan, I, O, S, W, R> SelectionScanService<'scan, I, O, S, W, R>
where
    I: instrumentation::Instruments,
    O: ObservationServicePort<Kit = I> + EvaluationBindingServicePort,
    S: TableRead,
    W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort
        + TableFillServicePort,
    R: Resources,
{
    /// Bind dependencies before candidate selection.
    pub(super) fn new(
        kit: &'scan I,
        owner: &'scan O,
        inputs: &'scan [S],
        resources: &'scan mut R,
        writer: &'scan mut W,
        scratch: SelectScratch<'scan>,
    ) -> Self {
        Self {
            kit,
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
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Result<Option<Vec<S::Cursor<'scan>>>, OperatorFault> {
        let inputs = self.inputs;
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
    ) -> crate::operands::types::FileDomain {
        match phase {
            crate::kernels::concepts::band::schema::PairPhase::SingleFileClean => {
                crate::operands::types::FileDomain::SingleFileClean
            }
            crate::kernels::concepts::band::schema::PairPhase::SingleFile
            | crate::kernels::concepts::band::schema::PairPhase::CrossFile => {
                crate::operands::types::FileDomain::General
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
}
impl<I, O, S, W, R> SelectionPathsServicePort for SelectionScanService<'_, I, O, S, W, R>
where
    I: instrumentation::Instruments,
    O: ObservationServicePort<Kit = I> + EvaluationBindingServicePort,
    S: TableRead,
    W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort
        + TableFillServicePort,
    R: Resources,
{
    /// Execute a distinct two-source select using sorted-band or pushdown equijoin.
    #[inline(never)]
    fn run_select_pair_distinct(
        &mut self,
        spec: SelectSpec<'_>,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault> {
        use crate::kernels::concepts::band::schema::PairContext;
        use crate::kernels::concepts::flat_eval::service::eval_proj;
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
                    crate::run::concepts::resources::service::clear(seen);
                }
                let projs = projections.get_or_insert_with(|| {
                    self.owner.compile_projections(&select.values, &columns)
                });
                if fields.is_empty() {
                    let out = &mut *writer;
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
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
                let dup = first_output_fields(seen, &fields, active.as_slice(), next_row);
                if dup == crate::run::concepts::row_groups::schema::Occurrence::Repeated {
                    for field in &mut fields {
                        let _discarded = field.pop();
                    }
                }
                Ok(())
            })
            .run_pair(select, &spec.args.probe);
        if !fields.is_empty() {
            let out = &mut *writer;
            for mut field in fields {
                if outcome.is_err() {
                    field.clear();
                }
                TableFillServicePort::column(out, field);
            }
        }
        outcome
    }

    /// Execute a two-source select using sorted-band or pushdown equijoin when eligible.
    fn run_select_pair(
        &mut self,
        spec: SelectSpec<'_>,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault> {
        use crate::kernels::concepts::band::schema::{BandHandled, PairContext};
        use crate::kernels::concepts::flat_eval::service::eval_proj;
        use crate::operator_catalog::collections::operators::select::types::Multiplicity;
        use crate::operator_catalog::concepts::select_execution::service::{
            Fallibility, has_fallible,
        };
        let select = spec.select;
        let inputs = self.inputs;
        if inputs.len() != 2 || has_fallible(&select.condition) == Fallibility::Fallible {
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
                    let out = &mut *writer;
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
                    );
                }
                for (field, proj) in fields.iter_mut().zip(projs.iter()) {
                    let word = eval_proj(proj, &pair, eval_fn)?;
                    field.push(word);
                }
                Ok(())
            })
            .run_pair(select, &spec.args.probe);
        if !fields.is_empty() {
            let out = &mut *writer;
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
        use crate::kernels::concepts::flat_eval::{
            schema::FlatVerdict,
            service::{eval_checks, eval_proj},
        };
        use crate::operator_catalog::collections::operators::select::types::Multiplicity;
        use crate::run::concepts::row_groups::schema::Occurrence;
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
        let mut scan = open_candidates_with_reach(
            plan.candidates,
            &spec.args.probe,
            inputs,
            spec.reaches,
            spec.phase,
        )?;
        let mut evaluator = self.owner.evaluation(resources);
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            evaluator.evaluate_row(term, &columns, rows, scratch.answers)
        };
        let outcome = (|| -> Result<(), OperatorFault> {
            while let Some(current) = next_candidate(&mut scan, last_hit)? {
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
                    let out = &mut *writer;
                    fields.extend(
                        std::iter::repeat_with(|| TableFillServicePort::take(out)).take(width),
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
                    if first_output_fields(scratch.seen, &fields, active.as_slice(), next)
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
            let out = &mut *writer;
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
impl<'scan, I, O, S, W, R> SelectionScanServicePort<'scan>
    for SelectionScanService<'scan, I, O, S, W, R>
where
    I: instrumentation::Instruments,
    O: ObservationServicePort<Kit = I> + EvaluationBindingServicePort,
    S: TableRead,
    W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort
        + TableFillServicePort,
    R: Resources,
{
    type Kit = I;
    fn observer(&self) -> &'scan Self::Kit {
        self.kit
    }
    fn empty_input(&self) -> Option<crate::steps::types::SourceOrdinal> {
        self.inputs
            .iter()
            .position(|reader| usize::from(reader.rows()) == 0)
            .map(Into::into)
    }
    fn scan(mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::scan)).into(), || {
                if self.run_select_pair(spec)?
                    == crate::kernels::concepts::band::schema::BandHandled::Handled
                {
                    return Ok(());
                }
                self.run_select_general(spec)
            })
    }
}
