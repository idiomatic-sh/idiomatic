//! A reader admitted by the select item is projected onto the supplied destination.
use super::interface::SelectionScanServicePort;
use super::types::{ScanReadiness, SelectSpec};
use crate::compare::types::Scalar;
use crate::compare::types::SourceAlias;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::types::SelectScratch;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_tables::{TestTable, TestWriter};
use crate::{operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName};
use crate::{test_dispatch, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::{
    table::types::{CellKind, KeyReach},
    table_write::interface::TableWriteServicePort as _,
};
use std::ops::Index;
use std::thread;

const SORTED: &str = "ryo_operators::kernels::concepts::band_paths::service::sorted";
const PUSHED: &str = "ryo_operators::kernels::concepts::band_paths::service::pushed";
const PAIRS: &str = "ryo_operators::kernels::concepts::band::service::run_pair";
const CURSOR: &str = "ryo_operators::operator_catalog::concepts::candidate_cursor::service::open";
const COMPILE: &str = "ryo_operators::kernels::concepts::flat_eval::service::compile_projections";
const SCAN: &str = "ryo_operators::kernels::concepts::selection_scan::service::scan";

#[test]
fn worker_selection_projects_the_bound_source_in_encounter_order() {
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    check_general(worker.selection());
    assert_eq!(kit, Calls(SCAN, 1));
}

#[test]
fn general_and_paired_scans_use_the_selected_observers() {
    check_routes(&super::factory::new(
        Recorder::default(),
        crate::kernels::concepts::band::factory::new(Recorder::default()),
        crate::kernels::concepts::band_paths::factory::new(Recorder::default()),
        crate::operator_catalog::concepts::candidate_cursor::factory::new(Recorder::default()),
        crate::kernels::concepts::flat_eval::factory::new(Recorder::default()),
    ));
}

fn check_routes<B>(policy: &B)
where
    B: SelectionBindingServicePort<
            Band: BandBindingServicePort<Kit = Recorder>,
            PairPaths: BandPathBindingServicePort<Kit = Recorder>,
            Candidates: CandidateCursorServicePort<Kit = Recorder>,
            Flat: FlatEvalServicePort<Kit = Recorder>,
        > + ObservationServicePort<Kit = Recorder>,
{
    let kit = policy.operation_observer();
    check_general(policy);
    assert_eq!(policy.bands().observer(), &Calls(PAIRS, 0));
    assert_eq!(policy.candidates().observer(), &Calls(CURSOR, 1));
    assert_eq!(policy.flat().observer(), &Calls(COMPILE, 1));
    assert_eq!(policy.operation_observer(), &Calls(SCAN, 1));
    let snapshot = kit.snapshot().expect("scan closed");
    let point = &snapshot.threads[&thread::current().id()].points[SCAN];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);

    check_pair(policy);
}

fn check_general<B>(policy: &B)
where
    B: SelectionBindingServicePort,
{
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a select")
    };
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[8], &[2], &[8]]);
    let readers = [table.reader()];
    let mut writer = TestWriter::new(&shape);
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
        plan: std::sync::Arc::default(),
    };
    let spec = SelectSpec {
        select: &select,
        args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let paths_policy = crate::kernels::concepts::selection_paths::factory::new(Off);
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let state = &mut work.worker.frame_mut().scratch;
    let scratch = SelectScratch::from(&mut *state);

    let service = B::Scan::from((
        policy,
        crate::kernels::concepts::selection_paths::service_test::open(
            &paths_policy,
            &worker,
            policy,
            readers.as_slice(),
            &mut work.context,
            &mut writer,
            scratch,
        ),
    ));
    assert_eq!(service.empty_input(), ScanReadiness::Ready);
    assert_eq!(service.scan(spec), Ok(()));
    assert_eq!(writer.finish().rows_as_words(), [[8], [2], [8]]);
    let empty = TestTable::from_rows(&shape, &[]);
    let empty_readers = [empty.reader()];
    let mut empty_writer = TestWriter::new(&shape);
    let empty_scratch = SelectScratch::from(&mut *state);
    let empty_scan = B::Scan::from((
        policy,
        crate::kernels::concepts::selection_paths::service_test::open(
            &paths_policy,
            &worker,
            policy,
            empty_readers.as_slice(),
            &mut work.context,
            &mut empty_writer,
            empty_scratch,
        ),
    ));
    assert_eq!(empty_scan.empty_input(), ScanReadiness::Empty(0.into()));
    assert_eq!(empty_scan.select_rows(spec), Ok(()));
    assert_eq!(
        empty_writer.finish().rows_as_words(),
        Vec::<Vec<u64>>::new()
    );
}

fn check_pair<B>(policy: &B)
where
    B: SelectionBindingServicePort<
            Band: BandBindingServicePort<Kit = Recorder>,
            PairPaths: BandPathBindingServicePort<Kit = Recorder>,
            Candidates: CandidateCursorServicePort<Kit = Recorder>,
            Flat: FlatEvalServicePort<Kit = Recorder>,
        > + ObservationServicePort<Kit = Recorder>,
{
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a select")
    };
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[8], &[2], &[8]]);
    let paths_policy = crate::kernels::concepts::selection_paths::factory::new(Off);
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let state = &mut work.worker.frame_mut().scratch;
    // A second, nonempty source must dispatch to the selected pair worker.
    let partner = TestTable::from_rows(&shape, &[&[5], &[7]]);
    let pair = [table.reader(), partner.reader()];
    let mut paired = Selection {
        values: vec![
            Scalar::Column(0.into(), 0.into(), CellKind::Number),
            Scalar::Column(1.into(), 0.into(), CellKind::Number),
        ],
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        plan: std::sync::Arc::default(),
    };
    let algorithms = policy.pair_paths().observer();
    assert_eq!(algorithms, &Calls(SORTED, 0));
    assert_eq!(algorithms, &Calls(PUSHED, 0));
    for (multiplicity, calls, answer) in [
        (
            Multiplicity::All,
            1,
            &[[8, 5], [8, 7], [2, 5], [2, 7], [8, 5], [8, 7]][..],
        ),
        (
            Multiplicity::Distinct,
            2,
            &[[8, 5], [8, 7], [2, 5], [2, 7]][..],
        ),
    ] {
        paired.multiplicity = multiplicity;
        let mut joined = TestWriter::new(&test_dispatch::numeric_shape(2));
        let paths = crate::kernels::concepts::selection_paths::service_test::open(
            &paths_policy,
            &worker,
            policy,
            &pair,
            &mut work.context,
            &mut joined,
            SelectScratch::from(&mut *state),
        );
        let scan = B::Scan::from((policy, paths));
        assert_eq!(scan.empty_input(), ScanReadiness::Ready);
        assert_eq!(
            scan.scan(SelectSpec {
                select: &paired,
                args,
                bucketed: [None, None],
                phase: PairPhase::CrossFile,
                reaches: [KeyReach::EveryPiece; 2],
            }),
            Ok(())
        );
        assert_eq!(joined.finish().rows_as_words(), answer);
        assert_eq!(algorithms, &Calls(SORTED, calls));
        assert_eq!(algorithms, &Calls(PUSHED, calls));
        assert_eq!(policy.bands().observer(), &Calls(PAIRS, calls));
        assert_eq!(policy.candidates().observer(), &Calls(CURSOR, 1));
        assert_eq!(policy.flat().observer(), &Calls(COMPILE, 1 + calls));
        assert_eq!(policy.operation_observer(), &Calls(SCAN, 1 + calls));
    }
    assert_eq!(policy.operation_observer(), &Calls(SORTED, 0));
    assert_eq!(policy.operation_observer(), &Calls(PUSHED, 0));
    assert_eq!(algorithms, &Calls(PAIRS, 0));
    assert_eq!(algorithms, &Calls(CURSOR, 0));
    assert_eq!(algorithms, &Calls(COMPILE, 0));
    assert_eq!(algorithms, &Calls(SCAN, 0));
    assert_eq!(policy.bands().observer(), &Calls(SORTED, 0));
    assert_eq!(policy.bands().observer(), &Calls(PUSHED, 0));
    assert_eq!(policy.bands().observer(), &Calls(CURSOR, 0));
    assert_eq!(policy.candidates().observer(), &Calls(COMPILE, 0));
    assert_eq!(policy.flat().observer(), &Calls(PAIRS, 0));
}

impl ProjectionWriterServicePort for TestWriter {
    type Sink = Self;
    fn projection(&mut self) -> &mut Self::Sink {
        self
    }
}

fn check(
    service: &(
         impl SelectionBindingServicePort<
        Band: BandBindingServicePort<Kit = ScanRecorder>,
        PairPaths: BandPathBindingServicePort<Kit = ScanRecorder>,
        Candidates: CandidateCursorServicePort<Kit = ScanRecorder>,
        Flat: FlatEvalServicePort<Kit = ScanRecorder>,
    > + ObservationServicePort<Kit = ScanRecorder>
     ),
) {
    assert_eq!(service.operation_observer().scope, "selection");
    assert_eq!(service.bands().observer().scope, "pairs");
    assert_eq!(service.pair_paths().observer().scope, "algorithms");
    assert_eq!(service.candidates().observer().scope, "cursor");
    assert_eq!(service.flat().observer().scope, "compiler");
}

fn check_scans<'a>(
    admitted: impl SelectionScanServicePort<'a>,
    invalid: impl SelectionScanServicePort<'a>,
    empty: impl SelectionScanServicePort<'a>,
) {
    let args = SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let recipe = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
        plan: std::sync::Arc::default(),
    };
    let invalid_recipe = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![
            Scalar::Column(0.into(), 0.into(), CellKind::Number),
            Scalar::Column(1.into(), 0.into(), CellKind::Number),
        ],
        plan: std::sync::Arc::default(),
    };
    let spec = SelectSpec {
        select: &recipe,
        args: &args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let malformed = SelectSpec {
        select: &invalid_recipe,
        ..spec
    };
    assert_eq!(admitted.empty_input(), ScanReadiness::Ready);
    assert_eq!(empty.empty_input(), ScanReadiness::Empty(1.into()));
    assert_eq!(empty.select_rows(spec), Ok(()));
    assert_eq!(admitted.scan(spec), Ok(()));
    assert_eq!(invalid.scan(malformed), Err(OperatorFault::MissingInput));
}

#[test]
fn missing_second_projection_discards_the_first_value_and_empty_input_skips_scan() {
    let [mut good, mut bad, mut vacant] =
        [(); 3].map(|()| test_operations::workload(OperatorName::Select, 4, Off).unwrap());
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[17], &[11]]);
    let empty = TestTable::from_rows(&shape, &[]);
    let readers = [table.reader()];
    let pair = [table.reader(), empty.reader()];
    let [mut output, mut skipped] = [(); 2].map(|()| TestWriter::new(&shape));
    let mut refused = TestWriter::new(&test_dispatch::numeric_shape(2));
    let kit = Recorder::default();
    let paths_policy = crate::kernels::concepts::selection_paths::factory::new(Off);
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let service = super::factory::new(
        ScanRecorder {
            scope: "selection",
            events: kit.clone(),
        },
        crate::kernels::concepts::band::factory::new(ScanRecorder {
            scope: "pairs",
            events: Recorder::default(),
        }),
        crate::kernels::concepts::band_paths::factory::new(ScanRecorder {
            scope: "algorithms",
            events: Recorder::default(),
        }),
        crate::operator_catalog::concepts::candidate_cursor::factory::new(ScanRecorder {
            scope: "cursor",
            events: Recorder::default(),
        }),
        crate::kernels::concepts::flat_eval::factory::new(ScanRecorder {
            scope: "compiler",
            events: Recorder::default(),
        }),
    );
    check(&service);
    let good_state = &mut good.worker.frame_mut().scratch;
    let bad_state = &mut bad.worker.frame_mut().scratch;
    let vacant_state = &mut vacant.worker.frame_mut().scratch;
    check_scans(
        crate::test_kernels::selection(
            &service,
            crate::kernels::concepts::selection_paths::service_test::open(
                &paths_policy,
                &worker,
                &service,
                &readers,
                &mut good.context,
                &mut output,
                SelectScratch::from(&mut *good_state),
            ),
        ),
        crate::test_kernels::selection(
            &service,
            crate::kernels::concepts::selection_paths::service_test::open(
                &paths_policy,
                &worker,
                &service,
                &readers,
                &mut bad.context,
                &mut refused,
                SelectScratch::from(&mut *bad_state),
            ),
        ),
        crate::test_kernels::selection(
            &service,
            crate::kernels::concepts::selection_paths::service_test::open(
                &paths_policy,
                &worker,
                &service,
                &pair,
                &mut vacant.context,
                &mut skipped,
                SelectScratch::from(&mut *vacant_state),
            ),
        ),
    );
    assert_eq!(output.finish().rows_as_words(), [[17], [11]]);
    assert_eq!(refused.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(skipped.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(service.bands().observer().events, Calls(PAIRS, 0));
    assert_eq!(service.candidates().observer().events, Calls(CURSOR, 2));
    assert_eq!(service.flat().observer().events, Calls(COMPILE, 2));
    let snapshot = kit
        .snapshot()
        .expect("successful and refused scan spans closed");
    let point = &snapshot.threads[&thread::current().id()].points[SCAN];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
}
mod loans;
