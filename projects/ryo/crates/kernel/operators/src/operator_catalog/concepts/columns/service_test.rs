//! Verify catalog column resolution and output shape helpers.
use super::service::{append, field, first, named, pick, sided};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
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
    assert_eq!(
        super::schema::WrittenStep::try_from((&steps, 1.into()))
            .expect("pos")
            .ordinal,
        1.into()
    );
    assert_eq!(
        <&Shape>::try_from(super::schema::StepShape {
            source: (&steps, 1.into()),
            shapes: &[&left, &right]
        }),
        Ok(&right)
    );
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
    let left = TestTable::from_rows(&shape, &[&[7], &[5], &[3], &[7], &[5]]);
    let right = TestTable::from_rows(&shape, &[&[3], &[7], &[7]]);
    let mut writer = TestWriter::new(&shape);
    owner
        .paired(&left.reader(), &right.reader(), [], &mut writer)
        .copy_matching(&[0.into()], RowHit::Hit)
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
        types::{Count, RowCount},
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
#[test]
fn copy_matching_compares_every_reordered_column_and_preserves_first_misses() {
    use super::interface::ColumnsServicePort as _;
    use crate::test_tables::{TestTable, TestWriter};
    use ryo_table::{table::types::RowHit, table_write::interface::TableWriteServicePort as _};
    let owner = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    let shape = crate::test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[3, 9], &[3, 8], &[2, 9], &[3, 8], &[1, 4]]);
    let right = TestTable::from_rows(&shape, &[&[9, 3], &[4, 1], &[3, 8]]);
    let mut writer = TestWriter::new(&shape);
    owner
        .paired(&left.reader(), &right.reader(), [], &mut writer)
        .copy_matching(&[1.into(), 0.into()], RowHit::Miss)
        .unwrap();
    assert_eq!(writer.finish().rows_as_words(), [vec![3, 8], vec![2, 9]]);
}

#[cfg(target_pointer_width = "64")]
impl TableColumnsServicePort for Overflow {
    type Cursor<'a> = crate::test_tables::TestCursor<'a>;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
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
    let mut writer = TestWriter::new(&shape);
    assert_eq!(
        owner
            .paired(&Overflow, &reader, [], &mut writer)
            .copy_matching(&[], ryo_table::table::types::RowHit::Hit),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(usize::from(writer.finish().rows()), 0);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::columns::service::copy_matching"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Failed"], 1);
}

use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operands::types::AsOfBound;
use crate::operator_catalog::collections::operators::ordered_match::types::{Input, Pairing};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{CellWord, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// A substituted policy selecting the earlier peer while retaining the original grouping behavior.
struct Earlier<M>(M);
impl<M: ObservationServicePort> ObservationServicePort for Earlier<M> {
    type Kit = M::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}
impl<M: OrderedMatchGroupsServicePort> OrderedMatchGroupsServicePort for Earlier<M> {
    fn pair_rows<Rows>(
        &self,
        left: &Input<'_, Rows>,
        right: &Input<'_, Rows>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: Option<&[CellWord]>,
        writer: &mut impl super::interface::RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumnsServicePort,
    {
        let policy = match pairing {
            Pairing::Nearest(_) => Pairing::Nearest(AsOfBound::Before),
            Pairing::Consume(_) => pairing,
        };
        self.0
            .pair_rows(left, right, output, policy, excluded, writer)
    }
    fn consume_inputs<'a, Rows>(
        &self,
        left: &Input<'a, Rows>,
        right: &Input<'a, Rows>,
        left_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
        right_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
        dictionary: &ryo_symbols::intern::types::Dictionary,
        emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumnsServicePort,
    {
        self.0
            .consume_inputs(left, right, left_opened, right_opened, dictionary, emit)
    }
}

#[test]
fn paired_worker_observes_the_selected_matching_policy_on_the_same_readers() {
    use crate::kernels::concepts::as_of_kernel::interface::AsOfKernelServicePort as _;
    use crate::test_tables::{TestTable, TestWriter};
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let kit = instrumentation::recording::Recorder::default();
    let worker =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    let shape = crate::test_dispatch::numeric_shape(2);
    let output = crate::test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[1, 4]]);
    let right = TestTable::from_rows(&shape, &[&[1, 2], &[1, 8], &[2, 3]]);
    let args = crate::operator_catalog::types::AsOfArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
        left_order: "1".to_owned().into(),
        right_order: "1".to_owned().into(),
        bound: AsOfBound::After,
        output: vec![OutputColumn {
            name: "0".to_owned().into(),
            side: Side::Right,
            column: "1".to_owned().into(),
        }],
    };
    let mut later = TestWriter::new(&output);
    assert_eq!(
        worker
            .paired(&left.reader(), &right.reader(), [], &mut later)
            .write_as_of(&args, &shape, &shape, None),
        Ok(())
    );
    assert_eq!(later.finish().rows_as_words(), [vec![8]]);
    let mut earlier = TestWriter::new(&output);
    assert_eq!(
        Earlier(worker)
            .paired(&left.reader(), &right.reader(), [], &mut earlier)
            .write_as_of(&args, &shape, &shape, None),
        Ok(())
    );
    assert_eq!(earlier.finish().rows_as_words(), [vec![2]]);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::collections::operators::as_of::item::run"];
    assert_eq!(point.calls, 2);
}
