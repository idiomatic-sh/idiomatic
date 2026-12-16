//! Original Unicode width, tab stop, newline and invalid-source cases.
use crate::operator_catalog::concepts::line_fit::schema::{LineFit, LineWidth};

use crate::cases::Recipe;
use crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort as _;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PlanInput;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::NodeTable;
use crate::test_tables::{TestTable, TestWriter};
use crate::test_worker::Context;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::FitsRenderedArguments,
    operator_catalog::types::OperatorName,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::collections::BTreeMap;

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/fits_rendered/service_test.rs";

#[test]
fn domain_fits_rendered_service_test_succeeds() {
    for (name, text, prefix, maximum, tab, within) in [
        (
            "a_tab_prefix_leaves_room_for_one_column",
            "x",
            "\t",
            5,
            4,
            true,
        ),
        ("a_tab_prefix_refuses_two_columns", "xx", "\t", 5, 4, false),
        (
            "wide_and_combining_characters_count_their_width",
            "界e\u{301}",
            "",
            3,
            4,
            true,
        ),
        ("a_later_line_counts_too", "x\n123456", "", 5, 4, false),
        (
            "a_carriage_return_line_feed_is_one_break",
            "123456\r\nx",
            "",
            6,
            4,
            true,
        ),
    ] {
        crate::cases::check(
            SOURCE,
            name,
            &Ok(if within {
                LineFit::Within
            } else {
                LineFit::Exceeds
            }),
            &LineFit::try_from((
                text.chars(),
                prefix.chars(),
                LineWidth(maximum),
                LineWidth(tab),
            )),
        );
    }
}

#[test]
fn refuses() {
    crate::cases::check(
        SOURCE,
        "a_zero_tab_width_is_not_an_operation",
        &Err(OperatorFault::WrongOperation),
        &LineFit::try_from(("x".chars(), "".chars(), LineWidth(5), LineWidth(0))),
    );
}

#[test]
fn source_not_text_before_rows() {
    let shape: Shape = vec![ShapeColumn {
        name: "span".to_owned().into(),
        kind: CellKind::Span,
    }]
    .into();
    let source = TestTable::from_rows(&shape, &[]);
    let arguments = FitsRenderedArguments {
        from: 0.into(),
        texts: Vec::new(),
        literals: vec![String::new().into()],
        span: "span".to_owned().into(),
        max_line: 80.into(),
        tab_width: 4.into(),
    };
    let mut writer = TestWriter::new(&shape);
    let dictionaries = ryo_symbols::factory::new(Off);
    let symbols = dictionaries.layer(&FrozenDictionary::default());
    let worker = crate::test_kernels::worker(dictionaries, Off);
    let mut file = Context {
        dictionaries: ryo_symbols::factory::new(Off),
        dictionary: symbols,
        rendered: BTreeMap::new(),
        bytes: vec![0xff],
    };
    let actual = crate::kernels::concepts::unary::factory::new(
        &worker,
        &source.reader(),
        &mut file,
        &mut writer,
        UnaryScratch {
            graph: &mut GraphScratch::default(),
            projected: &mut DistinctRows::default(),
            numbers: &mut Vec::new(),
        },
    )
    .fits_rendered(&arguments, &shape);
    assert_eq!(actual, Err(OperatorFault::SourceNotText));
    assert_eq!(writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(
        actual.expect_err("invalid UTF-8").to_string(),
        "a source that is no text"
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(FitsRendered, super::factory::new),
        OperatorName::FitsRendered,
        &[0],
        crate::test_operations::schema(),
        Recipe::Read,
    );
}

#[test]
fn dispatch_filters_the_wide_replacement_after_a_tab_but_keeps_it_on_a_fresh_line() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "span".to_owned().into(),
        kind: CellKind::Span,
    }]);
    let first = (1_u64 << u32::BITS) | 2;
    let second = (3_u64 << u32::BITS) | 4;
    let data = TestTable::from_rows(&shape, &[&[first], &[second]]);
    let call = OperatorCall::FitsRendered(FitsRenderedArguments {
        from: 0.into(),
        texts: Vec::new(),
        literals: vec!["界".to_owned().into()],
        span: "span".to_owned().into(),
        max_line: 5.into(),
        tab_width: 4.into(),
    });
    let mut work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![data],
        Off,
    )
    .unwrap();
    work.context.bytes = b"\tx\nx".to_vec();
    let NodeTable::Materialized(result) = crate::test_worker::execute(&mut work).unwrap() else {
        panic!("expected one fitting row")
    };
    assert_eq!(result.rows_as_words(), [[second]]);
}
