//! Verify single-row table and cursor trait adapters.
use super::interface::ColumnsServicePort as _;
use super::schema::{OpenedColumns, Pick, Row};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

#[test]
fn exposes_single_row_cells_and_column_cursors() {
    let row = Row {
        width: 2.into(),
        kind: |col| {
            if u32::from(col) == 0 {
                CellKind::Node
            } else {
                CellKind::Number
            }
        },
        value: |col| CellWord::from(u64::from(u32::from(col)) + 10),
    };
    assert_eq!(usize::from(row.width()), 2);
    assert_eq!(usize::from(row.rows()), 1);
    assert_eq!(row.kind(0.into()), CellKind::Node);
    assert_eq!(row.kind(1.into()), CellKind::Number);
    assert_eq!(u64::from(row.cell(0.into(), 0.into())), 10);
    assert_eq!(u64::from(row.column(1.into()).at(0.into())), 11);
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
