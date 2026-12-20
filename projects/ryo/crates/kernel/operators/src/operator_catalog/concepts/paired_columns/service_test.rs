//! The `paired_columns` service's behavior through its contract.

use super::interface::PairedColumnsServicePort;
use crate::kernels::concepts::as_of_kernel::interface::AsOfKernelServicePort as _;
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort as _;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{AsOfBound, OutputColumn, Side, StepInputs};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::{
    BorrowedIndex, DeclaredFieldIndex, DeclaredFieldIndices, ExtendedFields, NamedField,
    SelectedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{
    InputShapes, OutputShape, SidedOutput,
};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::AsOfArguments;
use crate::run::service_test::ScanRecorder;
use crate::test_tables::{TestCursor, TestTable, TestWriter};
use instrumentation::Instruments as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowHit, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
#[cfg(target_pointer_width = "64")]
use ryo_table::{
    stored_read::interface::StoredReadServicePort as StoredRead,
    table::types::{Count, RowCount, RowNumber},
};

/// Open the selected worker's session for a test scan.
pub(crate) fn open<'a, B, L, R, W, const N: usize>(
    worker: &'a B,
    left: &'a L,
    right: &'a R,
    related: [&'a R; N],
    writer: &'a mut W,
) -> B::Pair<'a, L, R, W, N>
where
    B: PairedBindingServicePort,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
{
    B::Pair::from((worker.pair_policy(), left, right, related, writer))
}

/// Keep the worker's choice of ordered matcher throughout this loan.
pub(crate) fn ordered_pair<'a, 'scan, S>(session: &'a mut S) -> impl OrderedPairServicePort + 'a
where
    'scan: 'a,
    S: PairedColumnsServicePort<'scan, 0, Right = <S as PairedColumnsServicePort<'scan, 0>>::Left>,
    S::Matcher: OrderedMatchGroupsServicePort,
{
    <S::Matcher as OrderedMatchGroupsServicePort>::Pair::from((
        session.matcher().group_policy(),
        session,
    ))
}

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
        SelectedFields::try_from((&left, [String::from("a").into()].as_slice()))
            .map(Vec::from)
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
    let out = OutputShape::try_from(SidedOutput {
        inputs: &[&left, &right],
        output: &[OutputColumn {
            name: String::from("x").into(),
            side: Side::Right,
            column: String::from("b").into(),
        }],
    })
    .map(Shape::from)
    .expect("sided");
    assert_eq!(out.as_ref()[0].kind, CellKind::Number);
}

#[test]
fn copy_matching_accepts_hits_in_input_order() {
    let kit = Recorder::default();
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let shape = Shape::from(vec![ShapeColumn {
        name: "value".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let left = TestTable::from_rows(&shape, &[&[7], &[5], &[3], &[7], &[5]]);
    let right = TestTable::from_rows(&shape, &[&[3], &[7], &[7]]);
    let mut writer = TestWriter::new(&shape);
    open(&owner, &left.reader(), &right.reader(), [], &mut writer)
        .copy_matching(&[0.into()], RowHit::Hit)
        .unwrap();
    assert_eq!(writer.finish().rows_as_words(), [vec![7], vec![3]]);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::paired_columns::service::copy_matching"];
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
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let shape = crate::test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[3, 9], &[3, 8], &[2, 9], &[3, 8], &[1, 4]]);
    let right = TestTable::from_rows(&shape, &[&[9, 3], &[4, 1], &[3, 8]]);
    let mut writer = TestWriter::new(&shape);
    open(&owner, &left.reader(), &right.reader(), [], &mut writer)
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
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let shape = Shape::from(Vec::new());
    let table = TestTable::from_rows(&shape, &[]);
    let reader = table.reader();
    let mut writer = TestWriter::new(&shape);
    assert_eq!(
        open(&owner, &Overflow, &reader, [], &mut writer).copy_matching(&[], RowHit::Hit),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(usize::from(writer.finish().rows()), 0);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::paired_columns::service::copy_matching"];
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
impl<M: OrderedMatchGroupsServicePort + ObservationServicePort> OrderedMatchGroupsServicePort
    for Earlier<M>
{
    type Policy = Self;
    fn group_policy(&self) -> &Self {
        self
    }
    type Pair<'a, 'scan, S>
        = Earlier<M::Pair<'a, 'scan, S>>
    where
        Self: 'a,
        'scan: 'a,
        S: PairedColumnsServicePort<
                'scan,
                0,
                Right = <S as PairedColumnsServicePort<'scan, 0>>::Left,
            > + 'a;
}
impl<'a, 'scan, M: OrderedMatchGroupsServicePort + ObservationServicePort + 'a, S>
    From<(&'a Earlier<M>, &'a mut S)> for Earlier<M::Pair<'a, 'scan, S>>
where
    'scan: 'a,
    S: PairedColumnsServicePort<'scan, 0, Right = <S as PairedColumnsServicePort<'scan, 0>>::Left>
        + 'a,
{
    fn from((policy, session): (&'a Earlier<M>, &'a mut S)) -> Self {
        let _binding = policy.operation_observer().span("earlier.bind".into());
        Self(M::Pair::from((policy.0.group_policy(), session)))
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
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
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
        open(&worker, &left.reader(), &right.reader(), [], &mut later).write_as_of(
            &args,
            &shape,
            &shape,
            FileScope::All
        ),
        Ok(())
    );
    assert_eq!(later.finish().rows_as_words(), [vec![8]]);
    let matching_kit = Recorder::default();
    let mut earlier = TestWriter::new(&output);
    assert_eq!(
        open(
            &crate::operator_catalog::concepts::paired_columns::factory::new(
                kit.clone(),
                Earlier(
                    crate::operator_catalog::concepts::ordered_match_groups::factory::new(
                        matching_kit.clone(),
                        crate::operator_catalog::concepts::ordered_match_keys::factory::new(
                            matching_kit.clone()
                        )
                    )
                ),
                crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
                CompositeProbeReader::default()
            ),
            &left.reader(),
            &right.reader(),
            [],
            &mut earlier
        )
        .write_as_of(&args, &shape, &shape, FileScope::All),
        Ok(())
    );
    assert_eq!(earlier.finish().rows_as_words(), [vec![2]]);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::collections::operators::as_of::item::run"];
    assert_eq!(point.calls, 2);
    let matching = matching_kit.snapshot().expect("the replacement completed");
    assert_eq!(
        matching.threads[&std::thread::current().id()].points["earlier.bind"].calls,
        1
    );
    assert!(
        matching
            .threads
            .values()
            .all(|thread| !thread.points.contains_key(
                "ryo_operators::operator_catalog::collections::operators::as_of::item::run"
            ))
    );
}

/// A selected probe can reject a sentinel even if the two physical words match.
#[derive(Clone, Copy)]
struct SkipWord(CellWord);

impl CompositeProbeBindingServicePort for SkipWord {
    type Reader<'a, L, R>
        = CompositeProbeReader<(&'a Self, &'a [L], &'a [R])>
    where
        L: ColumnReadServicePort + 'a,
        R: ColumnReadServicePort + 'a;

    fn word_match(&self, left: CellWord, right: CellWord) -> RowHit {
        if left == right && left != self.0 {
            RowHit::Hit
        } else {
            RowHit::Miss
        }
    }
}

#[test]
fn bound_columns_retain_the_selected_matcher_and_reordered_input() {
    let kit = Recorder::default();
    let matcher = crate::operator_catalog::concepts::ordered_match_groups::factory::new(
        kit.clone(),
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(kit.clone()),
    );
    let shape = crate::test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[13, 5], &[7, 11]]);
    let right = TestTable::from_rows(&shape, &[&[11, 7]]);

    let events = Recorder::default();
    check(
        &super::factory::new(
            ScanRecorder {
                scope: "membership",
                events: events.clone(),
            },
            &matcher,
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            SkipWord(13.into()),
        ),
        &matcher,
        &left,
        &right,
        &shape,
    );

    assert!(
        kit.snapshot()
            .unwrap()
            .threads
            .values()
            .all(|thread| !thread.points.contains_key("columns.contract"))
    );
    let snapshot = events.snapshot().expect("paired observer closed");
    let copies = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::paired_columns::service::copy_matching"];
    assert_eq!(copies.calls, 5);
    assert_eq!(copies.outcomes["Succeeded"], 5);
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["columns.contract"].calls,
        3
    );
}

fn check<'m, M>(
    binding: &(
         impl PairedBindingServicePort<Matcher = &'m M, PairKit = ScanRecorder>
         + ObservationServicePort<Kit = ScanRecorder>
     ),
    matcher: &'m M,
    left: &TestTable,
    right: &TestTable,
    shape: &Shape,
) where
    M: OrderedMatchGroupsServicePort + ObservationServicePort<Kit = Recorder>,
{
    assert_eq!(binding.operation_observer().scope, "membership");
    let source = left.reader();
    let lookup = right.reader();
    // A lookup with no rows must never inherit the previous session's memberships.
    let empty = TestTable::from_rows(shape, &[]);
    let mut unmatched = TestWriter::new(shape);
    for _ in 0_usize..2 {
        let mut selected = TestWriter::new(shape);
        check_columns(
            &mut open(binding, &source, &lookup, [], &mut selected),
            RowHit::Hit,
            matcher,
            binding.operation_observer(),
        );
        assert_eq!(selected.finish().rows_as_words(), [[7, 11]]);
        assert_eq!(
            open(binding, &source, &empty.reader(), [], &mut unmatched)
                .copy_matching(&[1.into(), 0.into()], RowHit::Hit),
            Ok(())
        );
    }
    assert_eq!(unmatched.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    let extra = TestTable::from_rows(shape, &[&[19, 23]]);
    let related = extra.reader();
    let mut rejected = TestWriter::new(shape);
    {
        let mut columns = open(
            binding,
            &source,
            &lookup,
            [&related, &lookup],
            &mut rejected,
        );
        let (_, _, bound_related, _) = columns.active_pair();
        assert_eq!(bound_related[0].column(1.into()).at(0.into()), 23.into());
        assert_eq!(bound_related[1].column(1.into()).at(0.into()), 7.into());
        check_columns(
            &mut columns,
            RowHit::Miss,
            matcher,
            binding.operation_observer(),
        );
    }
    assert_eq!(rejected.finish().rows_as_words(), [[13, 5]]);
}

fn check_columns<'a, 'm, M, S, const N: usize>(
    columns: &mut S,
    membership: RowHit,
    matcher: &'m M,
    recorder: &ScanRecorder,
) where
    'm: 'a,
    S: PairedColumnsServicePort<'a, N, Matcher = &'m M, Kit = ScanRecorder>,
    M: ObservationServicePort<Kit = Recorder>,
{
    assert!(std::ptr::eq(*columns.matcher(), matcher));
    assert!(std::ptr::eq(columns.recorder(), recorder));
    assert_eq!(columns.recorder().scope, "membership");
    assert_eq!(
        columns.probes().word_match(13.into(), 13.into()),
        RowHit::Miss
    );
    assert_eq!(
        columns.probes().word_match(11.into(), 11.into()),
        RowHit::Hit
    );
    let probes = columns.probes();
    let (active_left, active_right, _, _) = columns.active_pair();
    let left = [active_left.column(0.into()), active_left.column(1.into())];
    let right = [active_right.column(1.into()), active_right.column(0.into())];
    let probe = <S::Probes as CompositeProbeBindingServicePort>::Reader::from((
        probes,
        left.as_slice(),
        right.as_slice(),
    ));
    assert_eq!(probe.key_match(0.into(), 0.into()), RowHit::Miss);
    assert_eq!(probe.key_match(1.into(), 0.into()), RowHit::Hit);
    let same = <S::Probes as CompositeProbeBindingServicePort>::Reader::from((
        probes,
        left.as_slice(),
        left.as_slice(),
    ));
    assert_eq!(same.key_match(0.into(), 0.into()), RowHit::Miss);
    assert_eq!(same.key_match(1.into(), 1.into()), RowHit::Hit);
    assert_eq!(active_left.column(0.into()).at(0.into()), 13.into());
    assert_eq!(active_right.column(0.into()).at(0.into()), 11.into());
    let _span = columns.recorder().span("columns.contract".into());
    assert_eq!(
        columns.copy_matching(&[1.into(), 0.into()], membership),
        Ok(())
    );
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
        DeclaredFieldIndex::try_from((source, &first.name)).map(ColumnNumber::from),
        Ok(0.into())
    );
    assert_eq!(
        DeclaredFieldIndex::try_from((source, &missing)).map(ColumnNumber::from),
        Err(fault.clone())
    );
    assert_eq!(
        DeclaredFieldIndex::try_from(BorrowedIndex(source, "id".into())).map(ColumnNumber::from),
        Ok(0.into())
    );
    assert_eq!(
        DeclaredFieldIndex::try_from(BorrowedIndex(source, "missing".into()))
            .map(ColumnNumber::from),
        Err(fault.clone())
    );
    let names = [first.name.clone(), first.name.clone()];
    assert_eq!(
        DeclaredFieldIndices::try_from((source, names.as_slice())).map(Vec::from),
        Ok(vec![0.into(), 0.into()])
    );
    assert_eq!(
        SelectedFields::try_from((source, names.as_slice())).map(Vec::from),
        Ok(vec![first.clone(), first.clone()])
    );
    let bad = [first.name.clone(), missing];
    assert_eq!(
        DeclaredFieldIndices::try_from((source, bad.as_slice())).map(Vec::from),
        Err(fault.clone())
    );
    assert_eq!(
        SelectedFields::try_from((source, bad.as_slice())).map(Vec::from),
        Err(fault)
    );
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
