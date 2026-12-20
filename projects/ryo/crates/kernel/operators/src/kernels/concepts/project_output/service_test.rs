//! Behavioral proof of `ProjectOutputService` distinct projection and observer wiring.
use super::interface::ProjectOutputServicePort as _;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort as _;
use crate::kernels::concepts::unary_binding::interface::ProjectionOutput;
use crate::observation::interface::ObservationServicePort;
use crate::run::concepts::row_groups;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::recording::Recorder;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const PROJECT: &str = "ryo_operators::kernels::concepts::project_output::service::project";

struct StubWorker<G> {
    observer: ScanRecorder,
    groups: G,
}

impl<G> ObservationServicePort for StubWorker<G> {
    type Kit = ScanRecorder;

    fn operation_observer(&self) -> &Self::Kit {
        &self.observer
    }
}

impl<G: RowGroupsServicePort> GroupWorkerServicePort for StubWorker<G> {
    type Groups = G;

    fn row_groups(&self) -> &Self::Groups {
        &self.groups
    }
}

#[test]
fn project_output_emits_distinct_rows_and_records_observer() {
    let events = Recorder::default();
    let recorder = ScanRecorder {
        scope: "project",
        events: events.clone(),
    };
    let policy = super::factory::new(recorder.clone());
    assert_eq!(policy.observer().scope, "project");
    let groups = row_groups::factory::new(recorder.clone(), policy);
    let worker = StubWorker {
        observer: recorder,
        groups,
    };
    check(&worker);
    assert_eq!(events, Calls(PROJECT, 1));
}

fn check<W, P>(worker: &W)
where
    W: GroupWorkerServicePort<Groups: AsRef<P>> + ObservationServicePort,
    P: ProjectionOutput,
{
    let input_shape = Shape::from(vec![
        ShapeColumn {
            name: "a".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "b".to_owned().into(),
            kind: CellKind::Node,
        },
    ]);
    let output_shape = Shape::from(vec![ShapeColumn {
        name: "a".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let table = TestTable::from_rows(&input_shape, &[&[1, 10], &[2, 20], &[1, 30], &[3, 40]]);
    let source = table.reader();
    let mut writer = TestWriter::new(&output_shape);
    let mut seen = DistinctRows::default();
    let mut kept = RowBuffer::default();
    P::Writer::from((worker, &source, &mut writer, &mut seen, &mut kept))
        .project_distinct(&[ColumnNumber::from(0_u32)])
        .expect("project distinct");
    assert_eq!(writer.finish().rows_as_words(), [[1], [2], [3]]);
}
