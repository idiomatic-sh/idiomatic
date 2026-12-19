//! Original named span contracts, executed through the destination’s column writer.
use crate::cases::Recipe;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::operator_catalog::concepts::span_endpoints::interface::SpanEndpointsServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::ProjectArguments,
    operator_catalog::types::SpanBoundsArguments, prepare::types::PlanInput, run::types::NodeTable,
};
use Cell::{Number as number, Span as span};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const ORIGIN: &str = "crates/ryo/crates/operators/src/domain/span_bounds/service_test.rs";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    /// A stretch of a file, in bytes, as the engine holds it: `ryo_table::table::types::ByteSpan::NO_SPAN` when the parser gave none.
    Span(u32, u32),
    /// A whole number.
    Number(u64),
}

fn shape(kinds: impl IntoIterator<Item = CellKind>) -> Shape {
    kinds
        .into_iter()
        .enumerate()
        .map(|(ordinal, kind)| ShapeColumn {
            name: ordinal.to_string().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

fn table(row: &[Cell]) -> TestTable {
    let shape = shape(row.iter().map(|cell| match cell {
        Cell::Span(_, _) => CellKind::Span,
        Cell::Number(_) => CellKind::Number,
    }));
    let words = row
        .iter()
        .map(|cell| match *cell {
            Cell::Number(word) => word,
            Cell::Span(start, end) => (u64::from(start) << u32::BITS) | u64::from(end),
        })
        .collect::<Vec<_>>();
    TestTable::from_rows(&shape, &[&words])
}
fn subject((row, column): (Vec<Cell>, u32)) -> Result<[Cell; 2], OperatorFault> {
    let source = table(&row);
    let original = source.rows_as_words();
    let mut writer = TestWriter::new(&shape([CellKind::Number; 2]));
    let mut work = crate::test_operations::workload(OperatorName::SpanBounds, 1, Off).unwrap();
    let owner = crate::kernels::concepts::unary_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        Off,
    );
    let result = crate::kernels::concepts::unary::factory::new(
        &owner,
        &source.reader(),
        &mut work.context,
        &mut writer,
        UnaryScratch::from(&mut work.worker.frame_mut().scratch),
    )
    .append_endpoints(column.into());
    assert_eq!(source.rows_as_words(), original);
    result?;
    let rows = writer.finish().rows_as_words();
    let [words] = rows.as_slice() else {
        panic!("one input row")
    };
    let [lo, hi] = words.as_slice() else {
        panic!("two result columns")
    };
    Ok([number(*lo), number(*hi)])
}

#[test]
fn domain_span_bounds_service_test_succeeds() {
    crate::cases::check(
        ORIGIN,
        "endpoints_are_the_start_and_end_of_the_span",
        &Ok([number(4), number(7)]),
        &subject((vec![number(9), span(4, 7)], 1)),
    );
    crate::cases::check(
        ORIGIN,
        "empty_span_has_equal_endpoints",
        &Ok([number(0), number(0)]),
        &subject((vec![number(1), span(0, 0)], 1)),
    );
    crate::cases::check(
        ORIGIN,
        "duplicate_rows_answer_alike",
        &Ok([number(4), number(7)]),
        &subject((vec![number(9), span(4, 7)], 1)),
    );
    crate::cases::check(
        ORIGIN,
        "largest_offsets_are_checked_without_a_source_length_gate",
        &Ok([number(u64::from(u32::MAX)), number(u64::from(u32::MAX))]),
        &subject((vec![span(u32::MAX, u32::MAX)], 0)),
    );
}

#[test]
fn refuses() {
    crate::cases::check(
        ORIGIN,
        "missing_column_is_reported_by_index",
        &Err(OperatorFault::NoSuchColumn { index: 7.into() }),
        &subject((vec![], 7)),
    );
    crate::cases::check(
        ORIGIN,
        "a_number_is_not_a_span",
        &Err(OperatorFault::ShapeMismatch),
        &subject((vec![number(2)], 0)),
    );
    crate::cases::check(
        ORIGIN,
        "the_absent_span_has_no_bounds",
        &Err(OperatorFault::InvalidSpanBounds),
        &subject((vec![span(u32::MAX, 0)], 0)),
    );
    crate::cases::check(
        ORIGIN,
        "an_inverted_span_has_no_bounds",
        &Err(OperatorFault::InvalidSpanBounds),
        &subject((vec![span(6, 5)], 0)),
    );
}

#[test]
fn physical_text_map_dispatch() {
    let schema = shape([CellKind::Span]);
    let data = TestTable::from_rows(&schema, &[&[(2_u64 << u32::BITS) | 7]]);
    let origin = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/text_map/item_test.rs";
    let calls = [
        (
            "a_text_map_stage_runs_it",
            "operators.kernel.span-bounds",
            OperatorCall::SpanBounds(SpanBoundsArguments {
                from: 0.into(),
                span: "0".to_owned().into(),
                start_output: "start".to_owned().into(),
                end_output: "end".to_owned().into(),
            }),
            vec![(2_u64 << u32::BITS) | 7, 2_u64, 7_u64],
        ),
        (
            "a_projection_does_not_run_it",
            "operators.kernel.project",
            OperatorCall::Project(ProjectArguments {
                from: 0.into(),
                columns: vec!["0".to_owned().into()],
            }),
            vec![(2_u64 << u32::BITS) | 7],
        ),
    ];
    for (label, point, call, row) in calls {
        let recorder = Recorder::default();
        let mut worker = crate::test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &call,
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&schema),
            vec![data.clone()],
            recorder.clone(),
        )
        .unwrap();
        let NodeTable::Materialized(table) = crate::test_worker::execute(&mut worker).unwrap()
        else {
            panic!("nonempty output")
        };
        assert_eq!(table.rows_as_words(), [row]);
        let snapshot = recorder.snapshot().unwrap();
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(points[point].calls, 1);
        crate::cases::check(
            origin,
            label,
            &(point == "operators.kernel.span-bounds"),
            &points.contains_key("operators.kernel.span-bounds"),
        );
    }
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(SpanBounds, super::factory::new),
        OperatorName::SpanBounds,
        &[0],
        crate::cases::appended(&[
            ("start_output", CellKind::Number),
            ("end_output", CellKind::Number),
        ]),
        Recipe::Read,
    );
}

#[test]
fn dispatch_preserves_the_prefix_and_checks_every_row_of_the_named_span() {
    let schema = shape([CellKind::Number, CellKind::Span]);
    let call = OperatorCall::SpanBounds(SpanBoundsArguments {
        from: 0.into(),
        span: "1".to_owned().into(),
        start_output: "lo".to_owned().into(),
        end_output: "hi".to_owned().into(),
    });
    let first = (3_u64 << u32::BITS) | 8;
    let execute = |next: u64| {
        let data = TestTable::from_rows(&schema, &[&[27, first], &[13, next]]);
        let mut work = crate::test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &call,
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&schema),
            vec![data],
            Off,
        )
        .unwrap();
        crate::test_worker::execute(&mut work)
    };
    assert!(matches!(
        execute((7_u64 << u32::BITS) | 5),
        Err(OperatorFault::InvalidSpanBounds)
    ));
    let second = (7_u64 << u32::BITS) | 9;
    let NodeTable::Materialized(table) = execute(second).unwrap() else {
        panic!("two rows expected")
    };
    assert_eq!(
        table.rows_as_words(),
        [[27, first, 3, 8], [13, second, 7, 9]]
    );
}
