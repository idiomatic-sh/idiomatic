//! Exercise both strategy choices over the same pair of tables.
use crate::compare::concepts::evaluation_binding::interface::{
    EvaluationBindingServicePort, EvaluatorConstructorServicePort,
};
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Scalar, SourceAlias};
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::flat_eval;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::flat_eval::schema::{
    CompiledChecksRequest, FlatCheck, FlatChecks, FlatProj, FlatProjs, FlatVerdict,
    ProjectionSource, ScanFilter, SelectScanPlan,
};
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::{axis, band, select_uniqueness, selection_access, selection_scan};
use crate::kernels::service::KernelsService;
use crate::kernels::types::SelectScratch;
use crate::kernels::types::SelectionPolicies;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::candidate_cursor;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SelectArguments};
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{run_factory, test_dispatch, test_operations};
use candidate_cursor::{interface::CandidateRowsServicePort, schema::CandidateStep};
use flat_eval::interface::{FlatCompilerServicePort, FlatRowsConstructorServicePort};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{CellKind, KeyReach};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::{
    column_read::interface::ColumnReadServicePort,
    table::types::{CellWord, RowHit, RowNumber},
    table_read::interface::TableReadServicePort,
};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[derive(Clone)]
struct RejectPair;

impl BandBindingServicePort for RejectPair {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &Off
    }
    type Pair<'scan, P>
        = &'scan RejectPair
    where
        P: BandPathsServicePort + 'scan;
}

impl<'a, P> From<(&'a RejectPair, P)> for &'a RejectPair {
    fn from((binding, _): (&'a RejectPair, P)) -> Self {
        binding
    }
}

impl BandServicePort for &RejectPair {
    fn run_pair(&mut self, _request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        Err(OperatorFault::WrongBinding)
    }
}

#[derive(Clone)]
struct GeneralOnly<B>(B, Off);

impl<B: SelectionBindingServicePort> SelectionBindingServicePort for GeneralOnly<B> {
    type Flat = B::Flat;
    fn flat(&self) -> &Self::Flat {
        self.0.flat()
    }
    type PairPaths = B::PairPaths;
    fn pair_paths(&self) -> &Self::PairPaths {
        self.0.pair_paths()
    }
    type Candidates = B::Candidates;
    fn candidates(&self) -> &Self::Candidates {
        self.0.candidates()
    }
    type Band = RejectPair;
    fn bands(&self) -> &RejectPair {
        panic!("the general path must not request a band binding")
    }
    type Scan<'a, P>
        = GeneralScan<'a, P>
    where
        P: SelectionPathsServicePort + 'a,
        Self: 'a;
}

impl<'a, P, B> From<(&'a GeneralOnly<B>, P)> for GeneralScan<'a, P> {
    fn from((binding, paths): (&'a GeneralOnly<B>, P)) -> Self {
        Self(&binding.1, paths)
    }
}

struct GeneralScan<'a, P>(&'a Off, P);

impl<'scan, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for GeneralScan<'scan, P>
{
    type Kit = Off;
    fn observer(&self) -> &'scan Off {
        self.0
    }
    fn empty_input(&self) -> ScanReadiness {
        self.1.empty_input()
    }
    fn scan(mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.1.run_select_general(spec)
    }
}

#[test]
fn selection_and_nested_pair_strategy_can_be_replaced_independently() {
    let normal = product(selection_scan::factory::new(
        Off,
        band::factory::new(Off),
        crate::kernels::concepts::band_paths::factory::new(Off),
        candidate_cursor::factory::new(Off),
        flat_eval::factory::new(Off),
    ))
    .unwrap();
    assert_eq!(normal, [[5, 9], [5, 3], [2, 9], [2, 3]]);
    let rejected = product(selection_scan::factory::new(
        Off,
        RejectPair,
        crate::kernels::concepts::band_paths::factory::new(Off),
        candidate_cursor::factory::new(Off),
        flat_eval::factory::new(Off),
    ));
    assert_eq!(rejected, Err(OperatorFault::WrongBinding));
    assert_eq!(
        product(GeneralOnly(super::super::selection_policy(), Off)).unwrap(),
        normal
    );
}

fn product(
    binding: impl SelectionBindingServicePort + Clone + Send + Sync,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    select_rows(
        binding,
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        SelectionCase::Product,
    )
}

#[derive(Clone, Copy)]
enum SelectionCase {
    Product,
    DistinctSingle,
    DistinctPair,
}

#[test]
fn both_distinct_scans_use_the_unary_grouping_policy() {
    let (groups, calls) = grouping::traced(Projection::All);
    assert_eq!(
        select_rows(
            GeneralOnly(super::super::selection_policy(), Off),
            groups.clone(),
            SelectionCase::DistinctSingle
        )
        .unwrap(),
        [[5], [2]]
    );
    assert_eq!(calls.first.load(Ordering::Relaxed), 3);
    assert_eq!(calls.first_output_fields.load(Ordering::Relaxed), 0);
    assert_eq!(
        select_rows(
            GeneralOnly(super::super::selection_policy(), Off),
            groups,
            SelectionCase::DistinctPair
        )
        .unwrap(),
        [[5, 9], [5, 3], [2, 9], [2, 3]]
    );
    assert_eq!(calls.first.load(Ordering::Relaxed), 3);
    assert_eq!(calls.first_output_fields.load(Ordering::Relaxed), 6);
}

/// Count policy lookups independently of the cursor and compiler recorders.
struct CountSelections<W>(W, Cell<usize>);
impl<W: ObservationServicePort> ObservationServicePort for CountSelections<W> {
    type Kit = W::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}
impl<W: GroupWorkerServicePort> GroupWorkerServicePort for CountSelections<W> {
    type Groups = W::Groups;
    fn row_groups(&self) -> &Self::Groups {
        self.0.row_groups()
    }
}
impl<W: EvaluationBindingServicePort> EvaluationBindingServicePort for CountSelections<W> {
    fn evaluation<'a, D>(&'a self) -> impl EvaluatorConstructorServicePort<'a, D>
    where
        D: ScalarWordsServicePort + 'a,
    {
        self.0.evaluation()
    }
}
impl<W: SelectionWorkerServicePort> SelectionWorkerServicePort for CountSelections<W> {
    type Binding = W::Binding;
    fn selection(&self) -> &Self::Binding {
        self.1.set(self.1.get() + 1);
        self.0.selection()
    }
}

fn select_rows(
    binding: impl SelectionBindingServicePort + Clone + Send + Sync,
    groups: impl RowGroupsServicePort + ProjectionBinding + Clone + Send + Sync,
    case: SelectionCase,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    scan_rows(binding, groups, case, &Cell::default())
}

fn scan_rows(
    binding: impl SelectionBindingServicePort + Clone + Send + Sync,
    groups: impl RowGroupsServicePort + ProjectionBinding + Clone + Send + Sync,
    case: SelectionCase,
    calls: &Cell<usize>,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let policies = super::super::policies(
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        axis::factory::new(Off),
        binding,
        groups,
    );
    let worker = KernelsService::new(
        Off,
        crate::kernels::concepts::recipe_binding::factory::new(
            &run_factory::operator_catalog(Off),
            crate::compare::factory::new(run_factory::native_evaluation(&Off), Off),
            crate::compare::concepts::binding::factory::new(
                Off,
                crate::kernel_fixture::symbols(Off),
            ),
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: selection_access::factory::new(Off),
            },
            select_uniqueness::factory::new(Off),
        ),
        policies,
    );
    let mut work = test_operations::workload(OperatorName::Select, 2, Off)?;
    let shape = test_dispatch::numeric_shape(1);
    let (left, multiplicity) = match case {
        SelectionCase::Product => (
            TestTable::from_rows(&shape, &[&[5], &[2]]),
            Multiplicity::All,
        ),
        SelectionCase::DistinctSingle | SelectionCase::DistinctPair => (
            TestTable::from_rows(&shape, &[&[5], &[5], &[2]]),
            Multiplicity::Distinct,
        ),
    };
    let right = TestTable::from_rows(&shape, &[&[9], &[3]]);
    let readers = [left.reader(), right.reader()];
    let selected_readers = match case {
        SelectionCase::DistinctSingle => &readers[..1],
        SelectionCase::Product | SelectionCase::DistinctPair => readers.as_slice(),
    };
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(selected_readers.len()));
    let args = SelectArguments {
        sources: (0..selected_readers.len())
            .map(|step| SelectSource {
                step: step.into(),
                alias: SourceAlias::Unwritten,
            })
            .collect(),
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: (0..selected_readers.len())
            .map(|source| Scalar::Column(source.into(), 0.into(), CellKind::Number))
            .collect(),
        plan: Arc::default(),
    };
    let spec = SelectSpec {
        select: &select,
        args: &args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let state = &mut work.worker.frame_mut().scratch;
    let scratch = SelectScratch {
        seen: &mut state.projected,
        answers: &mut state.answers,
    };
    let worker = CountSelections(worker, Cell::default());
    let policy = worker.selection();
    crate::test_kernels::selection(
        policy,
        crate::kernels::concepts::selection_paths::service_test::open(
            &crate::kernels::concepts::selection_paths::factory::new(Off),
            &worker,
            policy,
            selected_readers,
            &mut work.context,
            &mut writer,
            scratch,
        ),
    )
    .scan(spec)?;
    calls.set(worker.1.get());
    Ok(writer.finish().rows_as_words())
}

#[derive(Clone)]
struct SkipFirst<W>(W);

impl<W: CandidateCursorServicePort> CandidateCursorServicePort for SkipFirst<W> {
    type Kit = W::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.observer()
    }
    type Scan<'a, 'q, S: TableReadServicePort + 'a>
        = W::Scan<'a, 'q, S>
    where
        Self: 'a;
    type CandidateCursor<'a, S: TableReadServicePort + 'a>
        = SkippingRows<'a, W, S>
    where
        Self: 'a;
}

impl<'a, 'q, W: CandidateCursorServicePort, S: TableReadServicePort + 'a>
    From<(&'a SkipFirst<W>, W::Scan<'a, 'q, S>)> for SkippingRows<'a, W, S>
{
    fn from((worker, scan): (&'a SkipFirst<W>, W::Scan<'a, 'q, S>)) -> Self {
        let mut cursor = W::CandidateCursor::from((&worker.0, scan));
        let _first = cursor.next_candidate(RowHit::Miss);
        Self(cursor)
    }
}

struct SkippingRows<'a, W: CandidateCursorServicePort + 'a, S: TableReadServicePort + 'a>(
    W::CandidateCursor<'a, S>,
);
impl<W: CandidateCursorServicePort, S: TableReadServicePort> CandidateRowsServicePort
    for SkippingRows<'_, W, S>
{
    fn next_candidate(&mut self, previous_hit: RowHit) -> CandidateStep<'_> {
        self.0.next_candidate(previous_hit)
    }
}

#[derive(Clone)]
struct Reversed<W>(W);

impl<W: FlatEvalServicePort> FlatEvalServicePort for Reversed<W> {
    type Kit = W::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.observer()
    }
    type Compiler<'a, C: ColumnReadServicePort + 'a>
        = Reversed<W::Compiler<'a, C>>
    where
        Self: 'a;
}

impl<'a, W: FlatEvalServicePort, C: ColumnReadServicePort + 'a>
    From<(&'a Reversed<W>, &'a [&'a [C]])> for Reversed<W::Compiler<'a, C>>
{
    fn from((worker, columns): (&'a Reversed<W>, &'a [&'a [C]])) -> Self {
        Self(W::Compiler::from((&worker.0, columns)))
    }
}

impl<'a, C, T: FlatCompilerServicePort<'a, C>> FlatCompilerServicePort<'a, C> for Reversed<T> {
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        self.0.compile_checks(preds)
    }
    fn bind_checks<'expr>(&self, request: CompiledChecksRequest<'_, 'expr>) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        self.0.bind_checks(request)
    }
    fn compile_projections<'expr>(&self, source: ProjectionSource<'expr>) -> FlatProjs<'expr, C>
    where
        'a: 'expr,
    {
        let values = match source {
            ProjectionSource::Dynamic(values) | ProjectionSource::Precompiled { values, .. } => {
                values
            }
        };
        values.iter().rev().map(FlatProj::from).collect()
    }
    fn plan_select_scan<'expr>(&self, filter: ScanFilter<'expr>) -> SelectScanPlan<'expr, C>
    where
        'a: 'expr,
    {
        self.0.plan_select_scan(filter)
    }
    fn predicate<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, [FlatCheck<'row, C>], E, FlatVerdict>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row,
    {
        self.0.predicate()
    }
    fn projection<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, FlatProj<'row, C>, E, CellWord>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row,
    {
        self.0.projection()
    }
}

#[test]
fn cursor_and_compiler_loans_are_independently_selected() {
    let skipped = selection_scan::factory::new(
        Off,
        RejectPair,
        crate::kernels::concepts::band_paths::factory::new(Off),
        SkipFirst(candidate_cursor::factory::new(Off)),
        flat_eval::factory::new(Off),
    );
    assert_eq!(
        product(GeneralOnly(skipped, Off)).unwrap(),
        [[5, 3], [2, 9], [2, 3]]
    );
    let reversed = selection_scan::factory::new(
        Off,
        band::factory::new(Off),
        crate::kernels::concepts::band_paths::factory::new(Off),
        candidate_cursor::factory::new(Off),
        Reversed(flat_eval::factory::new(Off)),
    );
    let expected = [[9, 5], [3, 5], [9, 2], [3, 2]];
    assert_eq!(
        product(GeneralOnly(reversed.clone(), Off)).unwrap(),
        expected
    );
    assert_eq!(product(reversed).unwrap(), expected);
}

#[test]
fn cursor_and_compiler_observe_their_own_worker_recorders() {
    let cursors = Recorder::default();
    let flat = Recorder::default();
    let binding = selection_scan::factory::new(
        Off,
        RejectPair,
        crate::kernels::concepts::band_paths::factory::new(Off),
        candidate_cursor::factory::new(cursors.clone()),
        flat_eval::factory::new(flat.clone()),
    );
    assert_eq!(
        product(GeneralOnly(binding, Off)).unwrap(),
        [[5, 9], [5, 3], [2, 9], [2, 3]]
    );
    let id = std::thread::current().id();
    let opened = cursors.snapshot().unwrap();
    let compiled = flat.snapshot().unwrap();
    let cursor_points = &opened.threads[&id].points;
    let flat_points = &compiled.threads[&id].points;
    let open = "ryo_operators::operator_catalog::concepts::candidate_cursor::service::open";
    let compile = "ryo_operators::kernels::concepts::flat_eval::service::compile_projections";
    assert_eq!(cursor_points[open].calls, 1);
    assert_eq!(flat_points[compile].calls, 1);
    assert!(!cursor_points.contains_key(compile));
    assert!(!flat_points.contains_key(open));
}

#[test]
fn general_and_pair_dispatch_reuse_the_policy_selected_for_the_scan() {
    let calls = Cell::default();
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let general = scan_rows(
        GeneralOnly(super::super::selection_policy(), Off),
        groups.clone(),
        SelectionCase::Product,
        &calls,
    )
    .unwrap();
    assert_eq!(general, [[5, 9], [5, 3], [2, 9], [2, 3]]);
    assert_eq!(calls.get(), 1);
    let paired = scan_rows(
        super::super::selection_policy(),
        groups,
        SelectionCase::Product,
        &calls,
    )
    .unwrap();
    assert_eq!(paired, general);
    assert_eq!(calls.get(), 1);
}

#[derive(Clone)]
struct RejectPaths(OperatorFault);

impl BandPathBindingServicePort for RejectPaths {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &Off
    }
    type Paths<'scan, 'read, 'cols, S, P, E, F>
        = &'scan RejectPaths
    where
        'cols: 'read,
        'read: 'scan,
        S: TableReadServicePort + 'cols,
        P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan;
}

impl<'a, S, C, P, E, F> From<(&'a RejectPaths, S, C, P, E, F)> for &'a RejectPaths {
    fn from((policy, ..): (&'a RejectPaths, S, C, P, E, F)) -> Self {
        policy
    }
}

impl BandPathsServicePort for &RejectPaths {
    fn sorted(&mut self, _request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        Ok(BandHandled::Fallback)
    }
    fn pushed(&mut self, _request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        Err(self.0.clone())
    }
}

#[test]
fn the_selected_pair_algorithms_control_both_product_paths() {
    let binding = selection_scan::factory::new(
        Off,
        band::factory::new(Off),
        RejectPaths(OperatorFault::NotRun),
        candidate_cursor::factory::new(Off),
        flat_eval::factory::new(Off),
    );
    assert_eq!(product(binding.clone()), Err(OperatorFault::NotRun));
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    assert_eq!(
        select_rows(binding.clone(), groups, SelectionCase::DistinctPair),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        product(GeneralOnly(binding, Off)).unwrap(),
        [[5, 9], [5, 3], [2, 9], [2, 3]]
    );
}
