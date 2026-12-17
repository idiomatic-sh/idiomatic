//! Scripted keyword fields for a nested brace format.
use super::super::interface::BraceFormatOutboundPort;
use crate::domain::format_syntax::types::{FormatFieldOrdinal, FormatInput};
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFieldCount, BraceFormatError, BraceFormatField, BraceFormatResult,
    BraceSelector, BraceSelectorText, BraceSpecText, ParsedBraceFormat,
};
/// Scripted keyword fields for a nested brace format.
pub(crate) struct BraceFormatFake;

impl BraceFormatOutboundPort for BraceFormatFake {
    fn parse(&self, input: FormatInput<'_>) -> BraceFormatResult {
        if input.0 == "{x" {
            return BraceFormatResult::Malformed(BraceFormatError::UnmatchedBracket);
        }
        assert_eq!(input.0, "{{}} {x:{width}}", "unsupported script");
        let field = |ordinal, context, name: &str, spec| BraceFormatField {
            ordinal: FormatFieldOrdinal(ordinal),
            context,
            selector: BraceSelector::Keyword(BraceSelectorText(name.to_owned())),
            selector_text: BraceSelectorText(name.to_owned()),
            format_spec: spec,
            conversion: None,
        };
        BraceFormatResult::Parsed(ParsedBraceFormat {
            fields: vec![
                field(
                    0,
                    BraceFieldContext::Literal,
                    "x",
                    Some(BraceSpecText("{width}".to_owned())),
                ),
                field(
                    1,
                    BraceFieldContext::FormatSpec {
                        parent_ordinal: FormatFieldOrdinal(0),
                    },
                    "width",
                    None,
                ),
            ],
            automatic_count: BraceFieldCount(0),
            indexed_count: BraceFieldCount(0),
            keyword_count: BraceFieldCount(2),
            nested_field_count: BraceFieldCount(1),
        })
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
