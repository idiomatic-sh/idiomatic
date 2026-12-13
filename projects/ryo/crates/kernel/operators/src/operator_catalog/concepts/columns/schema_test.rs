//! Verify catalog column resolution and output shape helpers.
use crate::operator_catalog::concepts::arguments::types::{OutputColumn, Side, StepInputs};
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::step_lookup::interface::StepLookup as _;
use ryo_table::{CellKind, Shape, ShapeColumn};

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
    let _first = [&left].primary().expect("first shape");
    let steps = StepInputs(vec![0.into(), 1.into()]);
    assert_eq!(steps.step_position(1.into()).expect("pos"), 1.into());
    let _second = steps.by_step(&[&left, &right], 1.into()).expect("by step");
    assert_eq!(
        left.named(&String::from("a").into()).expect("named").kind,
        CellKind::Node
    );
    assert_eq!(
        left.pick(&[String::from("a").into()]).expect("pick").len(),
        1
    );
    let combined =
        left.append_fields([ryo_table::ColumnName::from(String::from("c")).field(CellKind::Flag)]);
    assert_eq!(ryo_table::table::service::columns(&combined).len(), 2);
    let out = [&left, &right]
        .sided(&[OutputColumn {
            name: String::from("x").into(),
            side: Side::Right,
            column: String::from("b").into(),
        }])
        .expect("sided");
    assert_eq!(
        ryo_table::table::service::columns(&out)[0].kind,
        CellKind::Number
    );
}

#[test]
fn copy_matching_accepts_hits_in_input_order() {
    use super::interface::FilteredRows as _;
    use crate::test_tables::{TestTable, TestWriter};
    use ryo_table::{RowHit, TableWrite as _};
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::test_worker::kernels(kit.clone());
    let shape = Shape::from(vec![ShapeColumn {
        name: "value".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let table = TestTable::from_rows(&shape, &[&[7], &[5], &[3]]);
    let reader = table.reader();
    let cursors = reader.all_columns().unwrap();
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
use ryo_table::{CellWord, ColumnNumber, Count, RowCount, RowNumber, StoredRead};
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
    use super::interface::FilteredRows as _;
    use crate::test_tables::{TestTable, TestWriter};
    use ryo_table::TableWrite as _;
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::test_worker::kernels(kit.clone());
    let shape = Shape::from(Vec::new());
    let table = TestTable::from_rows(&shape, &[]);
    let reader = table.reader();
    let cursors = reader.all_columns().unwrap();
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
