//! Verify single-row table and cursor trait adapters.
use super::interface::ColumnsServicePort as _;
use super::schema::{OpenedColumns, Pick};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::concepts::row_write::{
    interface::RowWriteServicePort as _, schema::ProjectedRow,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

#[test]
fn projects_kinds_and_cells_into_a_single_stored_row() {
    let row = ProjectedRow {
        kinds: [CellKind::Node, CellKind::Number].into_iter(),
        values: [CellWord::from(10), CellWord::from(11)].into_iter(),
    };
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "ordinal".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    assert_eq!(
        row.kinds.clone().collect::<Vec<_>>(),
        [CellKind::Node, CellKind::Number]
    );
    let mut writer = TestWriter::new(&shape);
    writer.project_row(row);
    let result = writer.finish();
    assert_eq!(result.rows_as_words(), [[10, 11]]);
}

#[test]
fn bind_projection_checks_each_side_and_reuses_repeated_columns() {
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let name: ColumnName = "value".to_owned().into();
    let shape = Shape::from(vec![ShapeColumn {
        name: name.clone(),
        kind: CellKind::Number,
    }]);
    let left = TestTable::from_rows(&shape, &[&[11]]);
    let right = TestTable::from_rows(&shape, &[&[12]]);
    let left_reader = left.reader();
    let right_reader = right.reader();
    let mut writer = TestWriter::new(&shape);
    let mut owner = worker.paired(&left_reader, &right_reader, [], &mut writer);
    let input = Input {
        shape: &shape,
        order: &name,
        keys: &[],
    };

    let column = |side, source: &str| OutputColumn {
        name: name.clone(),
        side,
        column: source.to_owned().into(),
    };
    let mut left_opened = OpenedColumns::default();
    let mut right_opened = OpenedColumns::default();
    for side in [Side::Left, Side::Right] {
        assert!(matches!(
            owner.bind_projection(
                &input,
                &input,
                &[column(side, "unknown")],
                &mut left_opened,
                &mut right_opened
            ),
            Err(OperatorFault::NoColumnNamed(_))
        ));
    }
    let picks = owner
        .bind_projection(
            &input,
            &input,
            &[
                column(Side::Right, "value"),
                column(Side::Left, "value"),
                column(Side::Right, "value"),
            ],
            &mut left_opened,
            &mut right_opened,
        )
        .unwrap();
    assert_eq!(usize::from(left_opened.len), 1);
    assert_eq!(usize::from(right_opened.len), 1);
    assert_eq!(
        picks
            .into_iter()
            .map(|projected| {
                assert_eq!(projected.kind, CellKind::Number);
                match projected.source {
                    Pick::Left(cursor) | Pick::Right(cursor) => u64::from(cursor.at(0.into())),
                }
            })
            .collect::<Vec<_>>(),
        [12, 11, 12]
    );
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::columns::service::bind_projection"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 2);
}
