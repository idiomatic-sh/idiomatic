//! Verify catalog column resolution and output shape helpers.
use super::interface::ColumnsServicePort;
use crate::kernels::concepts::as_of_kernel::interface::AsOfKernelServicePort as _;
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
use crate::kernels::concepts::partitions::schema::{GraphColumns, Partitions};
use crate::kernels::concepts::partitions::schema::{PartitionBucket, PartitionProbe, PartitionRow};
use crate::operands::types::{AsOfBound, OutputColumn, Side, StepInputs};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort;
use crate::operator_catalog::concepts::columns::schema::{
    BorrowedIndex, DeclaredFieldIndex, DeclaredFieldIndices, ExtendedFields, NamedField,
    SelectedFields,
};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, SidedOutput};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::AsOfArguments;
use crate::test_tables::{TestCursor, TestTable, TestWriter};
use instrumentation::Instruments as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowHit, RowNumber, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
#[cfg(target_pointer_width = "64")]
use ryo_table::{
    stored_read::interface::StoredReadServicePort as StoredRead,
    table::types::{Count, RowCount},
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
    assert_eq!(<&Shape>::try_from(InputShapes(&[&left])), Ok(&left));
    assert_eq!(
        <&Shape>::try_from(InputShapes(&[])),
        Err(OperatorFault::MissingInput)
    );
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
        <&ShapeColumn>::try_from(NamedField(&left, &String::from("a").into()))
            .expect("named")
            .kind,
        CellKind::Node
    );
    assert_eq!(
        Vec::try_from(SelectedFields(&left, &[String::from("a").into()]))
            .expect("pick")
            .len(),
        1
    );
    let combined = Shape::from(ExtendedFields(
        &left,
        [ShapeColumn {
            name: String::from("c").into(),
            kind: CellKind::Flag,
        }],
    ));
    assert_eq!(combined.as_ref().len(), 2);
    let out = Shape::try_from(SidedOutput {
        inputs: &[&left, &right],
        output: &[OutputColumn {
            name: String::from("x").into(),
            side: Side::Right,
            column: String::from("b").into(),
        }],
    })
    .expect("sided");
    assert_eq!(out.as_ref()[0].kind, CellKind::Number);
}

#[test]
fn copy_matching_accepts_hits_in_input_order() {
    let kit = Recorder::default();
    let owner = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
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
    let owner = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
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
    type Cursor<'a> = TestCursor<'a>;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
        panic!("no columns")
    }
}
#[cfg(target_pointer_width = "64")]
#[test]
fn copy_matching_rejects_unaddressable_rows_before_filtering() {
    let kit = Recorder::default();
    let owner = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let shape = Shape::from(Vec::new());
    let table = TestTable::from_rows(&shape, &[]);
    let reader = table.reader();
    let mut writer = TestWriter::new(&shape);
    assert_eq!(
        owner
            .paired(&Overflow, &reader, [], &mut writer)
            .copy_matching(&[], RowHit::Hit),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(usize::from(writer.finish().rows()), 0);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::columns::service::copy_matching"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Failed"], 1);
}

/// A substituted policy selecting the earlier peer while retaining the original grouping behavior.
#[derive(Clone)]
struct Earlier<M>(M);
impl<M: ObservationServicePort> ObservationServicePort for Earlier<M> {
    type Kit = M::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}
impl<M: OrderedMatchGroupsServicePort> OrderedMatchGroupsServicePort for Earlier<M> {
    fn bind<'a, 'scan, S>(&'a self, session: &'a mut S) -> impl OrderedPairServicePort + 'a
    where
        S: ColumnsServicePort<'scan, 0, Right = <S as ColumnsServicePort<'scan, 0>>::Left>,
    {
        Earlier(self.0.bind(session))
    }
}
impl<M: OrderedPairServicePort> OrderedPairServicePort for Earlier<M> {
    fn pair_rows(
        &mut self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        let policy = match pairing {
            Pairing::Nearest(_) => Pairing::Nearest(AsOfBound::Before),
            Pairing::Consume(_) => pairing,
        };
        self.0.pair_rows(left, right, output, policy, excluded)
    }
}

#[test]
fn paired_worker_observes_the_selected_matching_policy_on_the_same_readers() {
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let shape = crate::test_dispatch::numeric_shape(2);
    let output = crate::test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[1, 4]]);
    let right = TestTable::from_rows(&shape, &[&[1, 2], &[1, 8], &[2, 3]]);
    let args = AsOfArguments {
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
        crate::kernels::concepts::paired_binding::factory::new(
            Earlier(
                crate::operator_catalog::concepts::ordered_match_groups::factory::new(kit.clone())
            ),
            crate::run::concepts::row_groups::factory::new(Off)
        )
        .paired(&left.reader(), &right.reader(), [], &mut earlier)
        .write_as_of(&args, &shape, &shape, None),
        Ok(())
    );
    assert_eq!(earlier.finish().rows_as_words(), [vec![2]]);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::collections::operators::as_of::item::run"];
    assert_eq!(point.calls, 2);
}

#[test]
fn bound_columns_reuse_readers_and_emit_partitioned_outputs() {
    let kit = Recorder::default();
    let groups = crate::operator_catalog::concepts::ordered_match_groups::factory::new(kit.clone());
    let shape = crate::test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[13, 5], &[7, 11]]);
    let right = TestTable::from_rows(&shape, &[&[11, 7]]);
    let mut selected = TestWriter::new(&shape);
    let mut output = TestWriter::new(&crate::test_dispatch::numeric_shape(3));
    let source = left.reader();
    check(
        &mut super::factory::new(
            &groups,
            &crate::run::concepts::row_groups::factory::new(Off),
            &source,
            &right.reader(),
            [],
            &mut selected,
        ),
        &groups,
        &source,
        &mut output,
    );
    assert_eq!(selected.finish().rows_as_words(), [[7, 11]]);
    assert_eq!(output.finish().rows_as_words(), [[1, 2, 3], [11, 42, 47]]);
    let snapshot = kit.snapshot().expect("paired observer closed");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["columns.contract"].calls,
        1
    );
}

fn check<'a, M>(
    columns: &mut impl ColumnsServicePort<'a, 0, Matcher = M>,
    matcher: &'a M,
    reader: &impl ColumnAccessServicePort,
    output: &mut impl RowOutputServicePort,
) {
    assert!(std::ptr::eq(columns.matcher(), matcher));
    let active = columns.active_pair();
    assert_eq!(active.left.column(0.into()).at(0.into()), 13.into());
    assert_eq!(active.right.column(0.into()).at(0.into()), 11.into());
    let kit = columns.recorder();
    assert_eq!(
        kit.measure("columns.contract".into(), || columns
            .copy_matching(&[1.into(), 0.into()], RowHit::Hit)),
        Ok(())
    );
    let mut opened = OpenedColumns::default();
    let value = reader.open_column(&mut opened, 1.into());
    assert_eq!(value.at(0.into()), 5.into());
    let keys = reader.bind_columns(&mut opened, &[1.into()]);
    assert_eq!(keys.as_ref()[0].at(1.into()), 11.into());
    check_partitions(keys.as_ref());
    assert_eq!(usize::from(opened.len), 1);
    assert_eq!(
        reader.require_spans([0.into()]),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        reader.require_spans([0.into(), 2.into()]),
        Err(OperatorFault::NoSuchColumn { index: 2.into() })
    );
    let ordinals = [ColumnNumber::from(1)];
    let single = reader.cursors(&ordinals);
    assert_eq!(single[0].at(1.into()), 11.into());
    let counted = reader.with_count(0.into(), &ordinals, &single, Some(31.into()), 2.into());
    check_words(&counted, &[5, 31, 2]);
    let all = reader.all_columns().unwrap();
    assert_eq!(all.len(), 2);
    check_words(&reader.selected(&all, 1.into()), &[7, 11]);
    check_words(
        &reader.with_field(&all, 0.into(), CellKind::Number, 17.into()),
        &[13, 5, 17],
    );
    check_words(
        &reader.with_fields(
            &all,
            1.into(),
            2.into(),
            |_| CellKind::Number,
            |i| {
                if usize::from(i) == 0 {
                    19.into()
                } else {
                    23.into()
                }
            },
        ),
        &[7, 11, 19, 23],
    );
    output.append_row(
        3.into(),
        |_| CellKind::Number,
        |i| (u64::from(u32::from(i)) + 1).into(),
    );
    let graph = GraphColumns {
        destination: value,
        keys,
        endpoints: [CellKind::Number; 2],
    };
    output.emit_partitioned(&graph, &[CellKind::Number], 1.into(), 42.into(), 47.into());
}

fn check_words(row: &impl TableColumnsServicePort, expected: &[u64]) {
    assert_eq!(usize::from(row.rows()), 1);
    assert_eq!(usize::from(row.width()), expected.len());
    for (index, &word) in (0..=u32::MAX).zip(expected) {
        assert_eq!(u64::from(row.column(index.into()).at(0.into())), word);
    }
}

#[test]
fn resolution_keeps_the_first_duplicate_and_reports_the_original_missing_name() {
    let first = ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    };
    let second = ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Number,
    };
    let shape = Shape::from(vec![first.clone(), second]);
    check_resolution(&first, &shape);
}

fn check_resolution(first: &ShapeColumn, source: &Shape) {
    let missing = ColumnName::from("missing".to_owned());
    let fault = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: missing.clone(),
        shape: source.clone(),
    }));
    assert_eq!(
        <&ShapeColumn>::try_from(NamedField(source, &first.name)),
        Ok(first)
    );
    assert_eq!(
        <&ShapeColumn>::try_from(NamedField(source, &missing)),
        Err(fault.clone())
    );
    assert_eq!(
        ColumnNumber::try_from(DeclaredFieldIndex(source, &first.name)),
        Ok(0.into())
    );
    assert_eq!(
        ColumnNumber::try_from(DeclaredFieldIndex(source, &missing)),
        Err(fault.clone())
    );
    assert_eq!(
        ColumnNumber::try_from(BorrowedIndex(source, "id".into())),
        Ok(0.into())
    );
    assert_eq!(
        ColumnNumber::try_from(BorrowedIndex(source, "missing".into())),
        Err(fault.clone())
    );
    let names = [first.name.clone(), first.name.clone()];
    assert_eq!(
        Vec::try_from(DeclaredFieldIndices(source, &names)),
        Ok(vec![0.into(), 0.into()])
    );
    assert_eq!(
        Vec::try_from(SelectedFields(source, &names)),
        Ok(vec![first.clone(), first.clone()])
    );
    let bad = [first.name.clone(), missing];
    assert_eq!(
        Vec::try_from(DeclaredFieldIndices(source, &bad)),
        Err(fault.clone())
    );
    assert_eq!(Vec::try_from(SelectedFields(source, &bad)), Err(fault));
    let extra = ShapeColumn {
        name: "more".to_owned().into(),
        kind: CellKind::Flag,
    };
    let mut expected = source.as_ref().to_vec();
    expected.push(extra.clone());
    assert_eq!(
        Shape::from(ExtendedFields(source, [extra])),
        Shape::from(expected)
    );
}

fn check_partitions(keys: &[impl ColumnReadServicePort]) {
    let mut index = Partitions::default();
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[5.into()])),
        None
    );
    assert_eq!(
        {
            let PartitionBucket { slot, candidate } =
                PartitionBucket::from(PartitionRow(&mut index, keys, 1.into()));
            slot.or_insert(candidate).get().first
        },
        1.into()
    );
    assert_eq!(
        {
            let PartitionBucket { slot, candidate } =
                PartitionBucket::from(PartitionRow(&mut index, keys, 0.into()));
            slot.or_insert(candidate).get().first
        },
        0.into()
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[5.into()])),
        Some(0.into())
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[11.into()])),
        Some(1.into())
    );
    assert_eq!(
        Option::<RowNumber>::from(PartitionProbe(&index, keys, &[99.into()])),
        None
    );
}
