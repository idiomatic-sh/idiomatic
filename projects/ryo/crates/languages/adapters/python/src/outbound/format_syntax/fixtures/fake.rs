//! Scripted percent conversion with dynamic width and precision.
use super::super::interface::FormatSyntaxOutboundPort;
use crate::domain::format_syntax::types::{
    FormatArgument, FormatCharacter, FormatDialect, FormatErrorKind, FormatFieldOrdinal,
    FormatFieldValue, FormatFlags, FormatInput, FormatParseError, FormatParseResult,
    FormatProperty, FormatQuantityMode, FormatScalarIndex, FormatSummary, ParsedFormat,
    PositionalConsumption,
};
/// Scripted percent conversion with dynamic width and precision.
pub(crate) struct FormatSyntaxFake;

impl FormatSyntaxOutboundPort for FormatSyntaxFake {
    fn parse(
        &self,
        input: FormatInput<'_>,
        FormatDialect::PercentString: FormatDialect,
    ) -> FormatParseResult {
        let prefix = input.0.trim_end_matches('%');
        let suffix = input.0.len() - prefix.len();
        assert!(suffix == 0 || !prefix.contains('%'), "unsupported script");
        if suffix > 0 && suffix.is_multiple_of(2) {
            return FormatParseResult::Parsed(ParsedFormat {
                fields: Vec::new(),
                summary: FormatSummary::default(),
            });
        }
        if suffix > 0 {
            return FormatParseResult::Malformed(FormatParseError {
                kind: FormatErrorKind::IncompleteFormat,
                character: None,
                index: FormatScalarIndex(input.0.chars().count()),
            });
        }
        assert_eq!(input.0, "%% %*.*s", "unsupported script");
        FormatParseResult::Parsed(ParsedFormat {
            fields: vec![FormatFieldValue {
                ordinal: FormatFieldOrdinal(0),
                argument: FormatArgument::Positional,
                conversion: FormatCharacter('s'),
                width: FormatQuantityMode::Star,
                precision: FormatQuantityMode::Star,
                flags: FormatFlags {
                    space_sign: FormatProperty::Absent,
                    alternate_form: FormatProperty::Absent,
                    sign: FormatProperty::Absent,
                    left_adjust: FormatProperty::Absent,
                    zero_pad: FormatProperty::Absent,
                },
            }],
            summary: FormatSummary {
                positional_consumption: PositionalConsumption(3),
                mapping_present: FormatProperty::Absent,
                dynamic_width: FormatProperty::Present,
                dynamic_precision: FormatProperty::Present,
            },
        })
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
