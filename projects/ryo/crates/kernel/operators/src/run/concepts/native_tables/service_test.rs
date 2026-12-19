//! Verify native tree relation materialization for base tree scans.
use super::interface::NativeTablesServicePort;
use super::schema::{BucketBudget, BucketMaterialize, BucketScan, NativeProjection};
use crate::compare::types::{Comparator, Scalar};
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Recording;
use crate::run::types::{ColumnMask, PreparedShapeId, TextCarriage, WriterSlot};
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    prepare::types::TreeForm, run::types::NativeExtent, run::types::NodeTable, test_operations,
    test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use instrumentation::recording::{PointSnapshot, Snapshot, ThreadSnapshot};
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::types::{ByteSpan, CellKind};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText};
use std::collections::{BTreeMap, HashMap};

#[test]
fn materializes_base_relation_tables() {
    let mut work = test_operations::workload(OperatorName::Base, 3, Off).expect("base workload");
    let output = test_worker::execute(&mut work).expect("base executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn materialize_preserves_native_input_faults_without_retaining_partial_tables() {
    let kit = Recorder::default();
    let point = PointSnapshot {
        calls: 6,
        counts: BTreeMap::new(),
        outcomes: BTreeMap::from([("Failed", 6)]),
    };
    let thread = ThreadSnapshot {
        points: BTreeMap::from([(
            "ryo_operators::run::concepts::native_tables::service::materialize",
            point,
        )]),
    };
    let expected = Recording(Snapshot {
        threads: HashMap::from([(std::thread::current().id(), thread)]),
    });
    check(
        &super::factory::new(
            kit.clone(),
            crate::run::concepts::writers::factory::new(kit.clone()),
        ),
        &expected,
    );
    assert_eq!(kit.snapshot(), Ok(expected.0));
}
fn check<T>(tables: &T, expected: &Recording)
where
    T: NativeTablesServicePort<Kit = Recorder>,
{
    assert_eq!(tables.observer(), &Recording(Snapshot::default()));
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes.clear();
    work.input.grammar_kinds = TestTable::vocabulary([]);
    {
        let writer = work.input.tree.writer(1.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.leave_node(1.into());
        let _root = writer.finished();
    }
    let shape = crate::test_dispatch::numeric_shape(1);
    let _previous = work
        .worker
        .frame_mut()
        .scratch
        .prepared
        .insert(work.node, PreparedShapeId(usize::MAX));
    for (form, column, extent, writer, fault) in [
        (
            TreeForm::Places,
            0,
            NativeExtent::Filled,
            WriterSlot::Source,
            OperatorFault::WrongOperation,
        ),
        (
            TreeForm::TokenLinks,
            0,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::WrongOperation,
        ),
        (
            TreeForm::Places,
            9,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::ShapeMismatch,
        ),
        (
            TreeForm::Places,
            4,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::InvalidSpan,
        ),
        (
            TreeForm::Elements,
            1,
            NativeExtent::Whole,
            WriterSlot::Source,
            OperatorFault::Unbound,
        ),
        (
            TreeForm::Places,
            0,
            NativeExtent::Whole,
            WriterSlot::Output(work.node),
            OperatorFault::NotRun,
        ),
    ] {
        let actual = T::Rows::from((
            tables,
            work.worker.frame_owner().lend(),
            &work.input,
            &mut work.context,
        ))
        .materialize(
            NativeProjection {
                writer,
                shape: &shape,
                form,
                columns: &[column.into()],
                used_columns: ColumnMask::ALL,
            },
            extent,
            0.into(),
        );
        assert_eq!(actual, Err(fault));
        assert_eq!(work.worker.frame().scratch.temporaries.len(), 0);
    }
    assert_eq!(tables.observer(), expected);
}

#[test]
fn places_skip_unlocated_nodes_and_properties_before_projection() {
    check_places(&super::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}
fn check_places<T>(tables: &T)
where
    T: NativeTablesServicePort,
{
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes = "a\nβ".as_bytes().to_vec();
    let writer = work.input.tree.writer(4.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_unlocated_node(0.into(), 0.into());
    writer.decoded_token(
        0.into(),
        0.into(),
        ByteSpan::NO_SPAN.start,
        ByteSpan::NO_SPAN.end,
        "body".into(),
    );
    writer.token(0.into(), 0.into(), 2.into(), 4.into());
    writer.leave_node(0.into());
    writer.leave_node(4.into());
    let _embedded = writer.embed(
        3.into(),
        EmbeddedText {
            text: "β".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.leave_node(2.into());
    let _root = writer.finished();

    for (extent, columns, expected) in [
        (NativeExtent::Own, vec![], vec![vec![], vec![]]),
        (NativeExtent::Whole, vec![], vec![vec![], vec![], vec![]]),
        (NativeExtent::Own, vec![0.into()], vec![vec![0], vec![3]]),
        (
            NativeExtent::Whole,
            vec![0.into()],
            vec![vec![0], vec![3], vec![4]],
        ),
        (
            NativeExtent::Whole,
            // Element ID followed by start/end lines, byte offsets and byte columns.
            vec![
                0.into(),
                3.into(),
                4.into(),
                5.into(),
                6.into(),
                7.into(),
                8.into(),
            ],
            vec![
                vec![0, 1, 2, 0, 4, 0, 2],
                vec![3, 2, 2, 2, 4, 0, 2],
                vec![4, 2, 2, 2, 4, 0, 2],
            ],
        ),
    ] {
        let table = T::Rows::from((
            tables,
            work.worker.frame_owner().lend(),
            &work.input,
            &mut work.context,
        ))
        .materialize(
            NativeProjection {
                writer: WriterSlot::Source,
                shape: &crate::test_dispatch::numeric_shape(columns.len()),
                form: TreeForm::Places,
                columns: &columns,
        used_columns: ColumnMask::ALL,
    },
            extent,
            0.into(),
        )
        .expect("located rows");
        assert_eq!(table.rows_as_words(), expected);
    }
}

#[test]
fn indexed_reads_preserve_position_order_and_release_invalid_projections() {
    check_positions(&super::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}
fn check_positions<T>(tables: &T)
where
    T: NativeTablesServicePort,
{
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    let writer = work.input.tree.writer(2.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    writer.leave_node(1.into());
    let _root = writer.finished();
    work.input.grammar_kinds = TestTable::vocabulary([17.into()]);
    let shape = crate::test_dispatch::numeric_shape(2);
    let projection = NativeProjection {
        writer: WriterSlot::Source,
        shape: &shape,
        form: TreeForm::Elements,
        columns: &[1.into(), 0.into()],
        used_columns: ColumnMask::ALL,
    };
    let rows = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .project(
        projection,
        NativeExtent::Whole,
        0.into(),
        &[1.into(), 0.into(), 1.into()],
    );
    assert_eq!(
        rows,
        Ok(TestTable::from_rows(
            &shape,
            &[&[17, 1], &[17, 0], &[17, 1]]
        ))
    );
    let invalid = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .project(projection, NativeExtent::Whole, 0.into(), &[0.into(), 2.into()]);
    assert_eq!(invalid, Err(OperatorFault::ShapeMismatch));
    assert_eq!(work.worker.frame().scratch.temporaries.len(), 1);
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, 17.into())),
    );
    let mut scan = BucketScan {
        projection,
        extent: NativeExtent::Whole,
        file: 0.into(),
        source_ordinal: 0.into(),
        condition: &condition,
        precomputed_required: None,
        max_bucket_rows: BucketBudget::Below(2.into()),
    };
    let declined = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .materialize_bucket(scan)
    .unwrap();
    assert!(matches!(declined, BucketMaterialize::Declined));
    assert_eq!(work.worker.frame().scratch.temporaries.len(), 1);
    scan.max_bucket_rows = BucketBudget::Below(3.into());
    let BucketMaterialize::Matched(bucket) = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .materialize_bucket(scan)
    .unwrap() else {
        panic!("bucket fits the larger row budget")
    };
    assert_eq!(bucket.column, 0.into());
    assert_eq!(
        bucket.table,
        TestTable::from_rows(&shape, &[&[17, 0], &[17, 1]])
    );
    work.input.grammar_kinds = TestTable::vocabulary([]);
    assert_eq!(
        T::Rows::from((
            tables,
            work.worker.frame_owner().lend(),
            &work.input,
            &mut work.context
        ))
        .materialize_bucket(scan)
        .err(),
        Some(OperatorFault::Unbound)
    );
    assert_eq!(work.worker.frame().scratch.temporaries.len(), 2);
}

#[test]
fn indexed_projection_respects_the_host_boundary_before_embedded_rows() {
    check_extent(&super::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}
fn check_extent<T>(tables: &T)
where
    T: NativeTablesServicePort,
{
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    let writer = work.input.tree.writer(3.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(0.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    let _embedded = writer.embed(
        1.into(),
        EmbeddedText {
            text: "a".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let _root = writer.finished();

    let shape = crate::test_dispatch::numeric_shape(1);
    let projection = NativeProjection {
        writer: WriterSlot::Source,
        shape: &shape,
        form: TreeForm::Elements,
        columns: &[],
        used_columns: ColumnMask::ALL,
    };
    work.input.extent = NativeExtent::Own;
    let beyond_host = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .project(
        projection,
        work.input.extent,
        0.into(),
        &[1.into(), 2.into()],
    );
    assert_eq!(beyond_host.err(), Some(OperatorFault::ShapeMismatch));
    assert_eq!(work.worker.frame().scratch.temporaries.len(), 0);

    let host = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .project(projection, work.input.extent, 0.into(), &[1.into()])
    .unwrap();
    assert_eq!(host.rows_as_words(), [[1]]);
    work.input.extent = NativeExtent::Whole;
    let whole = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .project(
        projection,
        work.input.extent,
        0.into(),
        &[2.into(), 1.into()],
    )
    .unwrap();
    assert_eq!(whole.rows_as_words(), [[2], [1]]);
    work.input.extent = NativeExtent::Filled;
    let filled = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .project(projection, work.input.extent, 0.into(), &[]);
    assert_eq!(filled.err(), Some(OperatorFault::WrongOperation));
    assert_eq!(work.worker.frame().scratch.temporaries.len(), 2);
}

#[test]
fn token_spellings_and_byte_coordinates_share_the_open_file() {
    check_tokens(&super::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}

fn check_tokens<T>(tables: &T)
where
    T: NativeTablesServicePort,
{
    let mut work = test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    work.context.bytes = "x\r\nβ\rZ".as_bytes().to_vec();
    work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
    let writer = work.input.tree.writer(3.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(1.into(), 0.into(), 3.into(), 5.into());
    writer.decoded_token(1.into(), 0.into(), 6.into(), 7.into(), "decoded".into());
    writer.leave_node(7.into());
    let _root = writer.finished();

    let projection = NativeProjection {
        writer: WriterSlot::Source,
        shape: &crate::test_dispatch::numeric_shape(1),
        form: TreeForm::Elements,
        columns: &[2.into()],
        used_columns: ColumnMask::ALL,
    };
    let actual = T::Rows::from((
        tables,
        work.worker.frame_owner().lend(),
        &work.input,
        &mut work.context,
    ))
    .materialize(projection, NativeExtent::Whole, 0.into())
    .unwrap()
    .rows_as_words();
    let expected = ["", "β", "decoded"].map(|text| {
        let TextLookup::Found(id) = work.context.find_word(text.as_bytes().into()) else {
            panic!("missing interned spelling {text:?}");
        };
        [u64::from(u32::from(id))]
    });
    assert_eq!(actual, expected);
    let places = NativeProjection {
        shape: &crate::test_dispatch::numeric_shape(4),
        form: TreeForm::Places,
        columns: &[3.into(), 4.into(), 7.into(), 8.into()],
        ..projection
    };
    assert_eq!(
        T::Rows::from((
            tables,
            work.worker.frame_owner().lend(),
            &work.input,
            &mut work.context
        ))
        .project(places, NativeExtent::Whole, 0.into(), &[2.into(), 1.into()])
        .unwrap()
        .rows_as_words(),
        [[3, 3, 0, 1], [2, 2, 0, 2]]
    );

    // Reuse the same byte offsets on another file without any line breaks.
    work.worker.ended();
    work.context.bytes = b"abcdefg".to_vec();
    assert_eq!(
        T::Rows::from((
            tables,
            work.worker.frame_owner().lend(),
            &work.input,
            &mut work.context
        ))
        .project(places, NativeExtent::Whole, 0.into(), &[2.into(), 1.into()])
        .unwrap()
        .rows_as_words(),
        [[1, 1, 6, 7], [1, 1, 3, 5]]
    );
    work.worker.ended();
    work.context.bytes.truncate(4);
    let before = work.worker.frame().scratch.temporaries.len();
    for invalid in [places, projection] {
        let result = T::Rows::from((
            tables,
            work.worker.frame_owner().lend(),
            &work.input,
            &mut work.context,
        ))
        .project(invalid, NativeExtent::Whole, 0.into(), &[1.into()]);
        assert!(matches!(result, Err(OperatorFault::InvalidSpan)));
        assert_eq!(work.worker.frame().scratch.temporaries.len(), before);
    }
}
