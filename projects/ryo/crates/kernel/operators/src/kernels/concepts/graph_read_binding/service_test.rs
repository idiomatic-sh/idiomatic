//! A refused graph request must not open physical columns.
use super::interface::{GraphReadBindingServicePort, GraphReaderServicePort as _};
#[cfg(target_pointer_width = "64")]
use super::interface_test::edges;
use super::types::{GraphBuffers, GraphRequest};
#[cfg(target_pointer_width = "64")]
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort as _;
#[cfg(target_pointer_width = "64")]
use crate::kernels::concepts::storage::schema::GraphFault;
#[cfg(target_pointer_width = "64")]
use crate::kernels::schema::Endpoints;
use crate::run::service_test::ScanRecorder;
use crate::test_dispatch;
use crate::test_tables::TestCursor;
use instrumentation::Instruments as _;
use instrumentation::recording::Recorder;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use std::cell::Cell;

struct CheckedSource {
    opens: Cell<usize>,
    end_kind: CellKind,
    rows: RowCount,
}
impl StoredReadServicePort for CheckedSource {
    fn width(&self) -> Count {
        2.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        if column == 0.into() {
            CellKind::Number
        } else {
            self.end_kind
        }
    }
    fn rows(&self) -> RowCount {
        self.rows
    }
    fn cell(&self, _: RowNumber, _: ColumnNumber) -> CellWord {
        panic!("no cells should be read")
    }
}

impl TableColumnsServicePort for CheckedSource {
    type Cursor<'a> = TestCursor<'a>;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
        self.opens.set(self.opens.get() + 1);
        panic!("invalid graph opened a cursor")
    }
}

#[test]
fn cycles_refuse_missing_or_incompatible_endpoints_before_opening_either_cursor() {
    let kit = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "physical reads",
        events: kit.clone(),
    }));
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["graph.read.observer"].calls, 1);
    assert_eq!(
        points["ryo_operators::kernels::concepts::graph_read_binding::service::read"].calls,
        2
    );
}

fn check<G>(selected: &G)
where
    G: GraphReadBindingServicePort<Kit = ScanRecorder>,
{
    assert_eq!(selected.observer().scope, "physical reads");
    let source = CheckedSource {
        opens: Cell::new(0),
        end_kind: CellKind::Node,
        rows: 1.into(),
    };
    let shape = test_dispatch::numeric_shape(2);
    for (name, expected) in [
        (
            "missing",
            TableError::NoSuchColumn {
                name: "missing".to_owned().into(),
                shape: shape.clone(),
            },
        ),
        ("1", TableError::ShapesDiffer),
    ] {
        let graph = G::Reader::from((selected, &source, GraphBuffers::Components));
        let result = graph.read(GraphRequest {
            shape: &shape,
            start: &"0".to_owned().into(),
            end: &name.to_owned().into(),
            partitions: &[],
        });
        assert_eq!(result.err(), Some(expected));
        assert_eq!(source.opens.get(), 0);
    }
    selected
        .observer()
        .measure("graph.read.observer".into(), || ());
}

#[cfg(target_pointer_width = "64")]
#[test]
fn cycle_overflow_preserves_the_shape_fault_and_missing_names_take_priority() {
    let source = CheckedSource {
        opens: Cell::new(0),
        end_kind: CellKind::Number,
        rows: usize::MAX.into(),
    };
    let shape = test_dispatch::numeric_shape(2);
    let mut endpoints = Endpoints {
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
    };
    assert!(matches!(
        edges(&super::interface_test::worker(), &source).component_edges(endpoints, &shape),
        Err(GraphFault::ShapeMismatch)
    ));
    let missing = "absent".to_owned().into();
    endpoints.end = &missing;
    assert!(
        matches!(edges(&super::interface_test::worker(),&source).component_edges(endpoints,&shape), Err(GraphFault::Table(TableError::NoSuchColumn{name,..})) if name==missing)
    );
    assert_eq!(source.opens.get(), 0);
}
