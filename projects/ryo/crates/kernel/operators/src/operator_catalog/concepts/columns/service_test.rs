//! Verify catalog column resolution and output shape helpers.
use super::service::{append, by_step, field, first, named, pick, position, sided};
use crate::operands::types::{OutputColumn, Side, StepInputs};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

#[test]
fn resolves_named_picked_and_sided_columns() {
    let left = Shape::from(vec![ShapeColumn {
        name: String::from("a").into(),
        kind: CellKind::Node,
    }]);
    let right = Shape::from(vec![ShapeColumn {
        name: String::from("b").into(),
        kind: CellKind::Number,
    }]);
    let _first = first(&[&left]).expect("first shape");
    let steps = StepInputs(vec![0.into(), 1.into()]);
    assert_eq!(position(&steps, 1.into()).expect("pos"), 1.into());
    let _second = by_step(&steps, &[&left, &right], 1.into()).expect("by step");
    assert_eq!(
        named(&left, &String::from("a").into()).expect("named").kind,
        CellKind::Node
    );
    assert_eq!(
        pick(&left, &[String::from("a").into()])
            .expect("pick")
            .len(),
        1
    );
    let combined = append(&left, [field(&String::from("c").into(), CellKind::Flag)]);
    assert_eq!(combined.as_ref().len(), 2);
    let out = sided(
        &[&left, &right],
        &[OutputColumn {
            name: String::from("x").into(),
            side: Side::Right,
            column: String::from("b").into(),
        }],
    )
    .expect("sided");
    assert_eq!(out.as_ref()[0].kind, CellKind::Number);
}

#[test]
fn copy_matching_accepts_hits_in_input_order() {
    use super::interface::ColumnsServicePort as _;
    use crate::test_tables::{TestTable, TestWriter};
    use ryo_table::{table::types::RowHit, table_write::interface::TableWriteServicePort as _};
    let kit = instrumentation::recording::Recorder::default();
    let owner =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    let shape = Shape::from(vec![ShapeColumn {
        name: "value".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let table = TestTable::from_rows(&shape, &[&[7], &[5], &[3]]);
    let reader = table.reader();
    let cursors = super::service::all_columns(&reader).unwrap();
    let mut writer = TestWriter::new(&shape);
    owner
        .copy_matching(&reader, &cursors, &mut writer, |row| {
            if u32::from(row) == 1 {
                RowHit::Miss
            } else {
                RowHit::Hit
            }
        })
        .unwrap();
    assert_eq!(writer.finish().rows_as_words(), [vec![7], vec![3]]);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::columns::service::copy_matching"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

#[cfg(target_pointer_width = "64")]
use ryo_table::{
    stored_read::interface::StoredReadServicePort as StoredRead,
    table::{
        schema::ColumnNumber,
        types::{CellWord, Count, RowCount, RowNumber},
    },
};
/// A logical table too large for the physical row address space.
#[cfg(target_pointer_width = "64")]
struct Overflow;
#[cfg(target_pointer_width = "64")]
impl StoredRead for Overflow {
    fn width(&self) -> Count {
        0.into()
    }
    fn rows(&self) -> RowCount {
        usize::MAX.into()
    }
    fn kind(&self, _: ColumnNumber) -> CellKind {
        panic!("no columns")
    }
    fn cell(&self, _: RowNumber, _: ColumnNumber) -> CellWord {
        panic!("no columns")
    }
}
#[cfg(target_pointer_width = "64")]
#[test]
fn copy_matching_rejects_unaddressable_rows_before_filtering() {
    use super::interface::ColumnsServicePort as _;
    use crate::test_tables::{TestTable, TestWriter};
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let kit = instrumentation::recording::Recorder::default();
    let owner =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    let shape = Shape::from(Vec::new());
    let table = TestTable::from_rows(&shape, &[]);
    let reader = table.reader();
    let cursors = super::service::all_columns(&reader).unwrap();
    let mut writer = TestWriter::new(&shape);
    assert_eq!(
        owner.copy_matching(&Overflow, &cursors, &mut writer, |_| panic!(
            "no predicate calls"
        )),
        Err(crate::OperatorFault::ShapeMismatch)
    );
    assert_eq!(usize::from(writer.finish().rows()), 0);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::columns::service::copy_matching"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Failed"], 1);
}
