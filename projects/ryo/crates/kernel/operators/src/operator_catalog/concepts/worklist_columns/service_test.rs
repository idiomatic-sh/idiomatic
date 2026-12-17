//! Verify named positions and partition columns on deliberately reordered readers.
use super::interface::WorklistColumnsServicePort;
use super::interface::WorklistColumnsSessionServicePort;
use super::schema::WorklistColumns;
use crate::operator_catalog::collections::operators::worklist::item_test;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_dispatch;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// First row of every bound column in declaration order.
#[derive(Debug, PartialEq, Eq)]
struct Projection {
    root_key: u64,
    edge_key: u64,
    roots: [u64; 2],
    edges: [u64; 5],
    kinds: [CellKind; 2],
}

impl<R: ColumnRead, E: ColumnRead, RK: AsRef<[R]>, EK: AsRef<[E]>>
    From<&WorklistColumns<R, E, RK, EK>> for Projection
{
    fn from(fields: &WorklistColumns<R, E, RK, EK>) -> Self {
        let [root] = fields.root_keys.as_ref() else {
            panic!("expected one root key")
        };
        let [edge] = fields.edge_keys.as_ref() else {
            panic!("expected one edge key")
        };
        Self {
            root_key: root.at(0.into()).into(),
            edge_key: edge.at(0.into()).into(),
            roots: fields.roots.map(|field| field.at(0.into()).into()),
            edges: fields.edges.map(|field| field.at(0.into()).into()),
            kinds: fields.kinds,
        }
    }
}

fn check<'scan, B, C>(worker: &'scan B, pair: C, roots: &Shape, edges: &Shape)
where
    B: WorklistColumnsServicePort<Policy = ScanRecorder>,
    C: PairedColumnsServicePort<'scan, 0> + 'scan,
{
    assert_eq!(worker.columns_policy().scope, "columns");
    let mut service = B::Session::from((worker.columns_policy(), pair));
    check_projection(&mut service, roots, edges);
}

fn check_projection<'scan>(
    service: &mut impl WorklistColumnsSessionServicePort<'scan>,
    roots: &Shape,
    edges: &Shape,
) {
    assert_eq!(
        service
            .pair()
            .active_pair()
            .left
            .column(2.into())
            .at(0.into()),
        7.into()
    );
    let args = item_test::declaration();
    let root_keys = [2.into()];
    let edge_keys = [5.into()];
    let missing = Shape::from(Vec::new());
    assert_eq!(
        service
            .bind_worklist(&args, &missing, edges, &root_keys, &edge_keys)
            .map(|fields| Projection::from(&fields)),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "root".to_owned().into(),
            shape: missing.clone(),
        })))
    );
    assert_eq!(
        service
            .bind_worklist(&args, roots, &missing, &root_keys, &edge_keys)
            .map(|fields| Projection::from(&fields)),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "source".to_owned().into(),
            shape: missing,
        })))
    );
    assert_eq!(
        service
            .bind_worklist(&args, roots, edges, &root_keys, &edge_keys)
            .map(|fields| Projection::from(&fields)),
        Ok(Projection {
            root_key: 7,
            edge_key: 8,
            roots: [10, 3],
            edges: [10, 20, 3, 4, 1],
            kinds: [CellKind::Node, CellKind::Number]
        })
    );
    assert_eq!(
        service
            .pair()
            .active_pair()
            .right
            .column(5.into())
            .at(0.into()),
        8.into()
    );
}

#[test]
fn source_and_transition_columns_keep_their_declared_roles() {
    let number = CellKind::Number;
    let roots = item_test::schema(&[
        ("root", CellKind::Node),
        ("state", number),
        ("root_key", number),
    ]);
    let edges = item_test::schema(&[
        ("after", number),
        ("before", number),
        ("rank", number),
        ("target", number),
        ("source", number),
        ("edge_key", number),
    ]);
    let left = TestTable::from_rows(&roots, &[&[10, 3, 7]]);
    let right = TestTable::from_rows(&edges, &[&[4, 3, 1, 20, 10, 8]]);
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(7));
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let events = Recorder::default();
    check(
        &super::factory::new(ScanRecorder {
            scope: "columns",
            events: events.clone(),
        }),
        pairs::open(&worker, &left.reader(), &right.reader(), [], &mut writer),
        &roots,
        &edges,
    );
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::worklist_columns::service::bind_worklist",
            3
        )
    );
}
