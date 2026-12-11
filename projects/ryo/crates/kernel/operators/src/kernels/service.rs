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
    AntiPhase, KernelDispatch, KernelProgress, KernelState, PrimaryCount, PullKind,
};
use crate::kernels::concepts::execute::service::{self as execute, check_step_ready};
use crate::kernels::concepts::keyed::schema::{Form, ProbeTarget, RestrictedTarget, SelectProbe};
use crate::kernels::concepts::keyed::service as keyed;
use crate::kernels::concepts::ordered_sets::service as sets;
use crate::kernels::concepts::recipe::types::{BoundOperation, PreparedStep, StepRecipe};
use crate::kernels::concepts::select::service as select_kernel;
use crate::kernels::concepts::select_order::service as select_order;
use crate::kernels::concepts::unary::service as unary;
use crate::kernels::interface::Kernels;
use crate::kernels::types::{Evaluation, KernelRun, Replacements, Swapped};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::select::types::{SelectArguments, Selection};
use crate::operator_catalog::concepts::arguments::types::ProbeMark;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::concepts::select_execution::service::{
    next_candidate, open_candidates,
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
use crate::run::concepts::writers::service::{finish, writer};
use crate::run::interface::{PlanInputs, Run as _};
use crate::run::service::{RunService, publish};
use crate::run::types::NodeTable;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_table::{ColumnRead, RowHit, RowNumber, StoredRead, TableRead, TableWrite, Tables};
use std::cell::OnceCell;

/// Concrete kernel set shared by all nodes of one graph.
#[derive(Clone, Debug)]
pub struct KernelsService<C, I> {
    /// Scalar evaluation supplied by the composition root.
    compare: C,
    /// Observer supplied by the composition root.
    instruments: I,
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
) -> SelectScanPlan<'a, C> {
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
    let mut conjuncts = Vec::new();
    flatten_conjuncts(&select.condition, &mut conjuncts);
    let pure = has_fallible(&select.condition) == Fallibility::Pure;
    let filtered = if pure && is_single {
        if let Some(b_col) = bucketed_first {
            conjuncts
                .into_iter()
                .filter(|conj| {
                    column_symbol_constraint(conj, 0.into(), b_col) != ColumnWordsMatch::Matched
                })
                .collect::<Vec<_>>()
        } else {
            conjuncts
        }
    } else {
        conjuncts
    };
    SelectScanPlan {
        candidates,
        checks: compile_checks(&filtered, columns),
    }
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

    /// Execute a two-source select using sorted-band or pushdown equijoin when eligible.
    fn run_select_pair<S>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut (impl TableWrite + ryo_table::TableFill),
        answers: &mut crate::compare::types::AnswerBank,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault>
    where
        S: TableRead,
    {
        use crate::kernels::concepts::band::schema::{BandHandled, PairContext};
        use crate::kernels::concepts::flat_eval::service::{compile_projections, eval_proj};
        use crate::operator_catalog::concepts::select_execution::service::{
            Fallibility, has_fallible,
        };
        let select = spec.select;
        if inputs.len() != 2
            || select.multiplicity != operators::select::types::Multiplicity::All
            || has_fallible(&select.condition) == Fallibility::Fallible
        {
            return Ok(BandHandled::Fallback);
        }
        let columns = inputs
            .iter()
            .map(crate::operator_catalog::concepts::columns::service::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let projections = compile_projections(&select.values, &columns);
        let mut fields = select
            .values
            .iter()
            .map(|_| writer.take())
            .collect::<Vec<_>>();
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, &columns, rows, answers, resources)
        };
        let ctx = PairContext {
            columns: &columns,
            bucketed: spec.bucketed,
            phase: spec.phase,
        };
        let outcome = crate::kernels::concepts::band::service::run_pair(
            select,
            &spec.args.probe,
            inputs,
            ctx,
            &mut eval,
            &mut |pair, eval_fn| {
                if fields.is_empty() {
                    writer.row(&[]);
                    return Ok(());
                }
                for (field, proj) in fields.iter_mut().zip(&projections) {
                    let word = eval_proj(proj, &pair, eval_fn)?;
                    field.push(word);
                }
                Ok(())
            },
        );
        for mut field in fields {
            if outcome.is_err() {
                field.clear();
            }
            ryo_table::TableFill::column(writer, field);
        }
        outcome
    }

    /// Visit rows in source order; a two-source semijoin stops consuming partners after the first match.
    fn run_select<S>(
        &self,
        spec: SelectSpec<'_>,
        inputs: &[S],
        resources: &mut impl Resources,
        writer: &mut (impl TableWrite + ryo_table::TableFill),
        scratch: &mut crate::kernels::schema::SelectScratch<'_>,
    ) -> Result<(), OperatorFault>
    where
        S: TableRead,
    {
        use crate::kernels::concepts::flat_eval::schema::FlatVerdict;
        use crate::kernels::concepts::flat_eval::service::{
            compile_projections, eval_checks, eval_proj,
        };
        if inputs.iter().any(|reader| usize::from(reader.rows()) == 0) {
            return Ok(());
        }
        if self.run_select_pair(spec, inputs, resources, writer, scratch.answers)?
            == crate::kernels::concepts::band::schema::BandHandled::Handled
        {
            return Ok(());
        }
        let select = spec.select;
        let columns = inputs
            .iter()
            .map(crate::operator_catalog::concepts::columns::service::all_columns)
            .collect::<Result<Vec<_>, _>>()?;
        let unique = select_kernel::distinct_columns(
            select,
            inputs,
            if spec.phase == crate::kernels::concepts::band::schema::PairPhase::SingleFileClean {
                crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
            } else {
                crate::operator_catalog::concepts::arguments::types::FileDomain::General
            },
        )?;
        crate::run::concepts::resources::service::clear(scratch.seen);
        let projections = compile_projections(&select.values, &columns);
        let mut fields = select
            .values
            .iter()
            .map(|_| writer.take())
            .collect::<Vec<_>>();
        let plan = plan_select_scan(
            select,
            ryo_table::Count::from(inputs.len()),
            spec.bucketed[0],
            &columns,
        );
        let mut scan = open_candidates(plan.candidates, &spec.args.probe, inputs)?;
        let mut last_hit = RowHit::Miss;
        let mut eval = |term: &Scalar, rows: &[RowNumber]| {
            self.evaluate_row(term, &columns, rows, scratch.answers, resources)
        };
        let outcome = (|| -> Result<(), OperatorFault> {
            while let Some(current) = next_candidate(&mut scan, last_hit)? {
                if !plan.checks.is_empty()
                    && eval_checks(&plan.checks, current, &mut eval)? == FlatVerdict::Fails
                {
                    last_hit = RowHit::Miss;
                    continue;
                }
                if select_kernel::is_repeated(unique.as_deref(), current, scratch.seen)?
                    == crate::run::concepts::row_groups::schema::Occurrence::Repeated
                {
                    last_hit = RowHit::Hit;
                    continue;
                }
                if fields.is_empty() {
                    writer.row(&[]);
                } else {
                    for (field, proj) in fields.iter_mut().zip(&projections) {
                        field.push(eval_proj(proj, current, &mut eval)?);
                    }
                }
                last_hit = RowHit::Hit;
            }
            Ok(())
        })();
        for mut field in fields {
            if outcome.is_err() {
                field.clear();
            }
            ryo_table::TableFill::column(writer, field);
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
        let step = if let Some(found) = cached_recipe(run.buffers, id, bound)? {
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
        let room = run.buffers.as_ref().store.read(&filtered).rows();
        let result = match writer(run.buffers, id, room) {
            Ok(mut out) => {
                let outcome = {
                    let state = run.buffers.as_mut();
                    let next_readers = keyed::open_restricted_readers(
                        &state.store,
                        handles,
                        term.source,
                        &filtered,
                    );
                    let mut scratch = crate::kernels::schema::SelectScratch {
                        seen: &mut state.projected,
                        answers: &mut state.answers,
                    };
                    self.run_select(
                        SelectSpec {
                            select: selection,
                            args: selection_key.arguments,
                            bucketed: [None, None],
                            phase: crate::kernels::concepts::band::schema::PairPhase::SingleFile,
                        },
                        &next_readers,
                        run.resources,
                        &mut out,
                        &mut scratch,
                    )
                };
                finish(&mut run.buffers.as_mut().store, out, outcome)
            }
            Err(fault) => Err(fault),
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
        let mut out = writer(
            run.buffers,
            run.node,
            sources.first().map_or(0.into(), StoredRead::rows),
        )?;
        let band = matches!(args.probe, ProbeMark::Probed(_)).then(|| {
            self.instruments
                .enter(crate::kernels::constants::SELECT_BAND.into())
        });
        let state = run.buffers.as_mut();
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
            },
            sources,
            run.resources,
            &mut out,
            &mut scratch,
        );
        if let Some(start) = band {
            self.instruments.leave(start, &[]);
        }
        let result = finish(&mut run.buffers.as_mut().store, out, answer)?;
        publish(run, result);
        Ok(KernelProgress::Done)
    }

    /// Advance a two-source `Call::Select` with native keyed and bucket-scan shortcuts.
    fn step_select_pair<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        node: &BoundNode,
        select: &Selection,
        args: &SelectArguments,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault>
    where
        Store: Tables,
        P: PlanInputs<Store>,
        R: Resources,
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
        if run.primary_reader.is_none()
            && let Some(bucketed) = crate::run::concepts::native_keyed::service::select_bucket(
                run,
                kept_ord,
                condition,
                &run.frame_slots[0],
            )?
        {
            run.primary_reader = Some(bucketed.reader);
            state.primary_counted = PrimaryCount::Counted;
            state.primary_bucket = Some(bucketed.column);
        }
        if let Some(done) = self.ensure_nonempty_primary(run, owner, kept_ord, state)? {
            return Ok(done);
        }
        let kept = execute::take_primary(run)?;
        let partner_slot = &run.frame_slots[1];
        let (matched, partner_bucket) = if let Some(reader) =
            crate::run::concepts::native_keyed::service::partner(
                run,
                condition,
                partner,
                &kept,
                partner_slot,
            )? {
            (reader, None)
        } else if let Some(bucketed) = crate::run::concepts::native_keyed::service::select_bucket(
            run,
            partner,
            condition,
            partner_slot,
        )? {
            (bucketed.reader, Some(bucketed.column))
        } else if let Some(id) = execute::missing_node(run, owner, partner)? {
            run.primary_reader = Some(kept);
            return Ok(KernelProgress::NeedNode(id));
        } else {
            (self.pull_ready(run, owner, partner, partner_slot)?, None)
        };
        if usize::from(matched.rows()) == 0 {
            run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let sources = select_order::order_pair_readers(partner, kept, matched);
        let bucketed =
            select_order::order_pair_readers(partner, state.primary_bucket, partner_bucket);
        self.finish_select_readers(run, select, args, &sources, bucketed)
    }

    /// Advance `Call::Select` (seeded closure, paired probe, or general multi-source).
    fn step_select<D, Store, P, R>(
        &self,
        run: &mut Evaluation<'_, D, Store, P, R>,
        node: &BoundNode,
        step: &StepRecipe,
        args: &SelectArguments,
        state: &mut KernelState<'_, Store, I::Start>,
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
        if node.source_shapes.len() == 2 {
            return self.step_select_pair(run, node, select, args, state);
        }
        if node.source_shapes.len() == 1 {
            let slot = OnceCell::new();
            let (source, bucket_col) = if let Some(bucketed) =
                crate::run::concepts::native_keyed::service::select_bucket(
                    run,
                    0.into(),
                    operators::select::item::condition(select),
                    &slot,
                )? {
                (bucketed.reader, Some(bucketed.column))
            } else if let Some(id) = execute::missing_node(run, owner, 0.into())? {
                return Ok(KernelProgress::NeedNode(id));
            } else {
                (self.pull_ready(run, owner, 0.into(), &slot)?, None)
            };
            return self.finish_select_readers(run, select, args, &[source], [bucket_col, None]);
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
        self.finish_select_readers(run, select, args, &sources, [None, None])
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
                    sets::finish_antijoin(run, node, args, &left, &right)?;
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
            probe_span: None,
            anti_phase: None,
            union_next: 0,
            anti_stack: Vec::new(),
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
