//! Unicode widths, tab stops, and line breaks in rendered replacements.
use super::schema::{LineFit, LineWidth, RenderedLine};
use crate::operator_catalog::errors::OperatorFault;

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
            &LineFit::try_from(RenderedLine {
                text: text.chars(),
                prefix: prefix.chars(),
                maximum: LineWidth(maximum),
                tab: LineWidth(tab),
            }),
        );
    }
}

#[test]
fn refuses() {
    crate::cases::check(
        SOURCE,
        "a_zero_tab_width_is_not_an_operation",
        &Err(OperatorFault::WrongOperation),
        &LineFit::try_from(RenderedLine {
            text: "x".chars(),
            prefix: "".chars(),
            maximum: LineWidth(5),
            tab: LineWidth(0),
        }),
    );
}
