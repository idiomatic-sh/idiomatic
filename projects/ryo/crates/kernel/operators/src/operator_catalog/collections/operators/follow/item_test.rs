//! Original graph behavior through borrowed table columns and a real table writer.
use crate::cases::Recipe;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphPublishServicePort as _;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operands::types::EdgeKeys, operator_catalog::errors::OperatorFault,
    operator_catalog::types::EdgeArguments, operator_catalog::types::OperatorName,
};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

/// Build the input schema in the order used by the source control.
fn shape() -> Shape {
    ["from", "to", "first", "second"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        })
        .to_vec()
        .into()
}

/// The writable result is deliberately a different handle from the original rows.
fn evaluate(
    edges: &[&[u64]],
    keys: &[&str],
    scratch: &mut GraphScratch,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let input = shape();
    let source = TestTable::from_rows(&input, edges);
    let arguments = EdgeArguments {
        edges: 0.into(),
        source: "from".to_owned().into(),
        destination: "to".to_owned().into(),
        keys: EdgeKeys::Written(keys.iter().map(|name| (*name).to_owned().into()).collect()),
    };
    let result = super::factory::new(&arguments).shape(&[&input])?;
    let mut output = TestWriter::new(&result);
    let partitions = match &arguments.keys {
        EdgeKeys::Written(names) => names.as_slice(),
        EdgeKeys::Unwritten => &[],
    };
    graph_reads::index(&graph_reads::worker(), &source.reader(), &mut *scratch)
        .index_graph(
            Endpoints {
                start: &arguments.source,
                end: &arguments.destination,
            },
            partitions,
            &input,
            Destinations::Fixed,
        )
        .and_then(|columns| {
            graph_reads::publish(&graph_reads::worker(), scratch, &columns, &mut output)
                .write_graph(Destinations::Fixed)
        })?;
    Ok(output.finish().rows_as_words())
}

#[test]
fn missing_partition_column_retains_the_requested_name_and_input_shape() {
    assert_eq!(
        evaluate(&[], &["absent"], &mut GraphScratch::default()),
        Err(OperatorFault::NoColumnNamed(Box::new(
            crate::operator_catalog::errors::NoColumnNamedFault {
                name: "absent".to_owned().into(),
                shape: shape(),
            }
        )))
    );
}

#[test]
fn scenario_follow_answers_each_source_s_fixed_points_and_no_row_for_a_dead_end() {
    let mut scratch = GraphScratch::default();
    let mut rows = evaluate(
        &[
            &[1, 3, 4, 0],
            &[1, 2, 4, 0],
            &[2, 2, 4, 0],
            &[3, 3, 4, 0],
            &[3, 1, 4, 0],
            &[7, 8, 4, 0],
            &[1, 7, 5, 0],
            &[7, 7, 5, 0],
        ],
        &["first"],
        &mut scratch,
    )
    .expect("fixed points");
    let source_one: Vec<_> = rows.iter().filter(|row| row.starts_with(&[4, 1])).collect();
    assert_eq!(source_one, [&vec![4, 1, 2], &vec![4, 1, 3]]);
    rows.sort_unstable();
    assert_eq!(
        rows,
        [
            [4, 1, 2],
            [4, 1, 3],
            [4, 2, 2],
            [4, 3, 2],
            [4, 3, 3],
            [5, 1, 7],
            [5, 7, 7]
        ]
    );
    assert_eq!(
        evaluate(&[&[9, 10, 0, 0]], &[], &mut scratch).expect("dead end"),
        Vec::<Vec<u64>>::new()
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Follow, super::factory::new),
        OperatorName::Follow,
        &[0],
        crate::cases::projected(&[("parent", CellKind::Node), ("child", CellKind::Node)]),
        Recipe::Read,
    );
}
