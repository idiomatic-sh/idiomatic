//! Original Unicode width, tab stop, newline and invalid-source cases.
use super::super::interface::FitsRenderedKernel as _;
use super::item::{LineFit, LineWidth, fits};
use crate::OperatorFault;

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

/// Model the same source-only worker capability that an empty operator sees.
struct InvalidDocument;
impl crate::Resources for InvalidDocument {
    fn find_word(
        &self,
        _text: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> ryo_symbols::lookup::types::TextLookup {
        panic!("empty input cannot access row words")
    }
    fn intern_word(
        &mut self,
        _text: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> ryo_symbols::lookup::types::TextId {
        panic!("empty input cannot access row words")
    }
    fn words(&self) -> &ryo_symbols::intern::types::Dictionary {
        panic!("empty input cannot access row words")
    }

    type Instruments = instrumentation::Off;
    type Render<'a> = Self;
    fn path(
        &self,
        _file: ryo_table::table::types::CellWord,
    ) -> ryo_symbols::lookup::types::TextBytes<'_> {
        panic!("empty input cannot read paths")
    }
    fn capture_path(
        &self,
        _file: ryo_table::table::types::CellWord,
    ) -> Result<crate::CapturePath, OperatorFault> {
        panic!("empty input cannot capture paths")
    }
    fn absent_word(&self) -> ryo_symbols::lookup::types::TextId {
        panic!("empty input cannot query absent words")
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        panic!("empty input cannot render rows")
    }
    fn source(&self) -> crate::OpenFileBytes<'_> {
        [0xff].as_slice().into()
    }
    fn symbols(&mut self) -> &mut ryo_symbols::intern::types::Dictionary {
        panic!("empty input cannot read row words")
    }
}
impl crate::RenderRows for InvalidDocument {
    fn render<'a>(
        &mut self,
        _requests: impl Iterator<Item = crate::RenderRequest<'a>>,
        _each: impl FnMut(crate::RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        panic!("empty input cannot render rows")
    }
}
#[test]
fn source_not_text_before_rows() {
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
    let worker = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    let actual = worker.fits_rendered(
        &arguments,
        &source.reader(),
        &shape,
        &mut InvalidDocument,
        &mut writer,
    );
    assert_eq!(actual, Err(OperatorFault::SourceNotText));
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
