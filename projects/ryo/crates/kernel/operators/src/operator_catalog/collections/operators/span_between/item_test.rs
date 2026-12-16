//! Original named span contracts, executed through the destination’s column writer.
use crate::cases::Recipe;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::operator_catalog::concepts::span_interval::interface::SpanIntervalServicePort as _;
use crate::operator_catalog::types::{OperatorCall, SpanBetweenArguments};
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::test_tables::{TestTable, TestWriter};
use crate::{operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName};
use Cell::{Number as number, Span as span};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const ORIGIN: &str = "crates/ryo/crates/operators/src/domain/span_between/service_test.rs";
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
fn subject(
    (row, from, to, source_length): (Vec<Cell>, u32, u32, usize),
) -> Result<Cell, OperatorFault> {
    let source = table(&row);
    let original = source.rows_as_words();
    let mut writer = TestWriter::new(&shape([CellKind::Span]));
    let mut work = crate::test_operations::workload(OperatorName::SpanBetween, 1, Off).unwrap();
    let owner = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let result = crate::kernels::concepts::unary::factory::new(
        &owner,
        &source.reader(),
        &mut work.context,
        &mut writer,
        UnaryScratch::from(&mut work.worker.frame_mut().scratch),
    )
    .append_interval([from.into(), to.into()], source_length.into());
    assert_eq!(source.rows_as_words(), original);
    result?;
    let rows = writer.finish().rows_as_words();
    let [words] = rows.as_slice() else {
        panic!("one input row")
    };
    let [packed] = words.as_slice() else {
        panic!("one result column")
    };
    Ok(span(
        u32::try_from(packed >> u32::BITS).unwrap(),
        u32::try_from(*packed & u64::from(u32::MAX)).unwrap(),
    ))
}

#[test]
fn domain_span_between_service_test_succeeds() {
    crate::cases::check(
        ORIGIN,
        "forward_endpoints_use_authored_operand_order",
        &Ok(span(4, 7)),
        &subject((vec![span(4, 9), span(0, 7)], 0, 1, 9)),
    );
    crate::cases::check(
        ORIGIN,
        "reversed_operands_compose_the_other_way",
        &Ok(span(0, 9)),
        &subject((vec![span(4, 9), span(0, 7)], 1, 0, 9)),
    );
    crate::cases::check(
        ORIGIN,
        "empty_span_at_zero_length_source",
        &Ok(span(0, 0)),
        &subject((vec![span(0, 0), span(0, 0)], 0, 1, 0)),
    );
    crate::cases::check(
        ORIGIN,
        "byte_intervals_need_not_begin_on_a_character_boundary",
        &Ok(span(1, 3)),
        &subject((vec![span(1, 2), span(2, 3)], 0, 1, "λx".len())),
    );
    crate::cases::check(
        ORIGIN,
        "both_absent_spans_stay_absent",
        &Ok(span(u32::MAX, 0)),
        &subject((vec![span(u32::MAX, 0), span(u32::MAX, 0)], 0, 1, 0)),
    );
    crate::cases::check(
        ORIGIN,
        "absent_left_with_valid_right_stays_absent",
        &Ok(span(u32::MAX, 0)),
        &subject((vec![span(u32::MAX, 0), span(0, 3)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "absent_right_with_valid_left_stays_absent",
        &Ok(span(u32::MAX, 0)),
        &subject((vec![span(0, 3), span(u32::MAX, 0)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "source_length_boundary_is_inclusive",
        &Ok(span(0, 3)),
        &subject((vec![span(0, 2), span(1, 3)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "largest_offsets_never_wrap_when_the_source_holds_them",
        &Ok(span(u32::MAX, u32::MAX)),
        &subject({
            (
                vec![span(u32::MAX, u32::MAX), span(u32::MAX, u32::MAX)],
                0,
                1,
                usize::MAX,
            )
        }),
    );
}

#[test]
fn refuses() {
    crate::cases::check(
        ORIGIN,
        "absent_left_still_validates_an_overlong_right",
        &Err(OperatorFault::InvalidSpan),
        &subject((vec![span(u32::MAX, 0), span(0, 4)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "absent_left_still_validates_an_inverted_right",
        &Err(OperatorFault::InvalidSpan),
        &subject((vec![span(u32::MAX, 0), span(3, 2)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "absent_right_still_validates_an_overlong_left",
        &Err(OperatorFault::InvalidSpan),
        &subject((vec![span(0, 4), span(u32::MAX, 0)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "absent_right_still_validates_an_inverted_left",
        &Err(OperatorFault::InvalidSpan),
        &subject((vec![span(3, 2), span(u32::MAX, 0)], 0, 1, 3)),
    );
    crate::cases::check(
        ORIGIN,
        "composition_that_reverses_its_interval_is_refused",
        &Err(OperatorFault::InvalidSpan),
        &subject((vec![span(7, 8), span(0, 6)], 0, 1, 8)),
    );
    crate::cases::check(
        ORIGIN,
        "source_length_one_short_is_refused",
        &Err(OperatorFault::InvalidSpan),
        &subject((vec![span(0, 2), span(1, 3)], 0, 1, 2)),
    );
    crate::cases::check(
        ORIGIN,
        "largest_offsets_exceed_an_empty_source",
        &Err(OperatorFault::InvalidSpan),
        &subject({
            (
                vec![span(u32::MAX, u32::MAX), span(u32::MAX, u32::MAX)],
                0,
                1,
                0,
            )
        }),
    );
    crate::cases::check(
        ORIGIN,
        "missing_right_column_is_reported_by_index",
        &Err(OperatorFault::NoSuchColumn { index: 1.into() }),
        &subject((vec![number(1)], 0, 1, 0)),
    );
    crate::cases::check(
        ORIGIN,
        "lookups_precede_the_type_check",
        &Err(OperatorFault::ShapeMismatch),
        &subject((vec![number(1), span(u32::MAX, 0)], 0, 1, 0)),
    );
    crate::cases::check(
        ORIGIN,
        "leftmost_missing_column_is_reported_first",
        &Err(OperatorFault::NoSuchColumn { index: 8.into() }),
        &subject((vec![], 8, 9, 0)),
    );
    crate::cases::check(
        ORIGIN,
        "inverted_left_does_not_hide_a_wrong_right_type",
        &Err(OperatorFault::ShapeMismatch),
        &subject((vec![span(3, 2), number(1)], 0, 1, 3)),
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(SpanBetween, super::factory::new),
        OperatorName::SpanBetween,
        &[0],
        crate::cases::appended(&[("output", CellKind::Span)]),
        Recipe::Read,
    );
}

#[test]
fn dispatch_uses_the_active_files_length_and_authored_endpoint_order() {
    let schema = shape([CellKind::Span; 2]);
    let packed = |start: u64, end: u64| (start << u32::BITS) | end;
    let first = [packed(3, 5), packed(1, 2)];
    let second = [packed(4, 6), packed(2, 3)];
    let data = TestTable::from_rows(&schema, &[&first, &second]);
    let call = OperatorCall::SpanBetween(SpanBetweenArguments {
        from: 0.into(),
        start: "1".to_owned().into(),
        end: "0".to_owned().into(),
        output: "interval".to_owned().into(),
    });
    let execute = |source: &[u8]| {
        let mut work = crate::test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &call,
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&schema),
            vec![data.clone()],
            Off,
        )
        .unwrap();
        work.context.bytes = source.to_vec();
        crate::test_worker::execute(&mut work)
    };
    assert!(matches!(execute(b"abcde"), Err(OperatorFault::InvalidSpan)));
    let NodeTable::Materialized(result) = execute(b"abcdef").unwrap() else {
        panic!("two intervals expected")
    };
    assert_eq!(
        result.rows_as_words(),
        [
            [first[0], first[1], packed(1, 5)],
            [second[0], second[1], packed(2, 6)],
        ]
    );
}
