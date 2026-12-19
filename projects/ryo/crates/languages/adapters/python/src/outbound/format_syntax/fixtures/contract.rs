//! Every percent parser distinguishes escapes, argument consumption and malformed input.
use super::super::interface::FormatSyntaxOutboundPort;
use crate::domain::format_syntax::types::{
    FormatDialect, FormatErrorKind, FormatInput, FormatParseResult,
};

/// Check consumption and the scalar offset of an incomplete conversion.
pub(crate) fn check(adapter: &impl FormatSyntaxOutboundPort) {
    let dialect = FormatDialect::PercentString;
    let FormatParseResult::Parsed(parsed) = adapter.parse(FormatInput("%% %*.*s"), dialect) else {
        panic!("a valid dynamic conversion must parse");
    };
    assert_eq!(parsed.fields.len(), 1);
    assert_eq!(parsed.summary.positional_consumption.0, 3);
    let FormatParseResult::Parsed(escaped) = adapter.parse(FormatInput("100%%"), dialect) else {
        panic!("escaped percent must be literal");
    };
    assert_eq!(escaped.fields.len(), 0_usize);
    assert_eq!(escaped.summary.positional_consumption.0, 0);
    let FormatParseResult::Malformed(error) = adapter.parse(FormatInput("é%"), dialect) else {
        panic!("an incomplete conversion must be diagnosed");
    };
    assert_eq!(error.kind, FormatErrorKind::IncompleteFormat);
    assert_eq!(error.index.0, 2);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
