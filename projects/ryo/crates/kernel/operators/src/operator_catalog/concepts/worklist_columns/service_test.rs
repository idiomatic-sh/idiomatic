//! Verify named positions and partition columns on deliberately reordered readers.
use super::interface::WorklistColumnsServicePort;
use crate::operator_catalog::collections::operators::worklist::item_test;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as _;
use crate::operator_catalog::concepts::columns::service_test as pairs;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

fn check<'scan>(
    service: &mut impl WorklistColumnsServicePort<'scan>,
    roots: &Shape,
    edges: &Shape,
) {
    let args = item_test::declaration();
    let root_keys = [2.into()];
    let edge_keys = [5.into()];
    let missing = Shape::from(Vec::new());
    assert!(matches!(
        service.bind_worklist(&args, roots, &missing, &root_keys, &edge_keys),
        Err(OperatorFault::NoColumnNamed(_))
    ));
    let fields = service
        .bind_worklist(&args, roots, edges, &root_keys, &edge_keys)
        .expect("all bound");
    assert_eq!(fields.root_keys.as_ref()[0].at(0.into()), 7.into());
    assert_eq!(fields.edge_keys.as_ref()[0].at(0.into()), 8.into());
    assert_eq!(fields.roots[0].at(0.into()), 10.into());
    assert_eq!(fields.roots[1].at(0.into()), 3.into());
    for (field, expected) in fields.edges.iter().zip([10_u64, 20, 3, 4, 1]) {
        assert_eq!(field.at(0.into()), expected.into());
    }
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
    let roots = item_test::schema(&[("root", number), ("state", number), ("root_key", number)]);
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
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    check(
        &mut super::factory::new(pairs::open(
            &worker,
            &left.reader(),
            &right.reader(),
            [],
            &mut writer,
        )),
        &roots,
        &edges,
    );
}
