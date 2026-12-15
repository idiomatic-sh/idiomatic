//! Original Unicode width, tab stop, newline and invalid-source cases.
use super::item::{LineFit, LineWidth, fits};
use crate::OperatorFault;
use crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort as _;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort as _;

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
            &fits(
                text.chars(),
                prefix.chars(),
                LineWidth(maximum),
                LineWidth(tab),
            ),
        );
    }
}

#[test]
fn refuses() {
    crate::cases::check(
        SOURCE,
        "a_zero_tab_width_is_not_an_operation",
        &Err(OperatorFault::WrongOperation),
        &fits("x".chars(), "".chars(), LineWidth(5), LineWidth(0)),
    );
}

#[test]
fn source_not_text_before_rows() {
    use ryo_symbols::intern::interface::InternServicePort as _;
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let shape: ryo_table::table::schema::Shape = vec![ryo_table::table::types::ShapeColumn {
        name: "span".to_owned().into(),
        kind: ryo_table::table::types::CellKind::Span,
    }]
    .into();
    let source = crate::test_tables::TestTable::from_rows(&shape, &[]);
    let arguments = crate::FitsRenderedArguments {
        from: 0.into(),
        texts: Vec::new(),
        literals: vec![String::new().into()],
        span: "span".to_owned().into(),
        max_line: 80.into(),
        tab_width: 4.into(),
    };
    let mut writer = crate::test_tables::TestWriter::new(&shape);
    let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
    let symbols = dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let worker = crate::test_worker::kernels(dictionaries, instrumentation::Off);
    let mut file = crate::test_worker::Context {
        dictionaries: ryo_symbols::factory::new(instrumentation::Off),
        dictionary: symbols,
        rendered: std::collections::BTreeMap::new(),
        bytes: vec![0xff],
    };
    let actual = worker
        .unary(&source.reader(), &mut file, &mut writer)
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
        crate::OperatorName::FitsRendered,
        &[0],
        crate::test_operations::schema(),
        crate::cases::Recipe::Read,
    );
}
