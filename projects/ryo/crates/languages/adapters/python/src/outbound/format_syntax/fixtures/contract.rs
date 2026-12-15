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
    let FormatParseResult::Malformed(error) = adapter.parse(FormatInput("é%"), dialect) else {
        panic!("an incomplete conversion must be diagnosed");
    };
    assert_eq!(error.kind, FormatErrorKind::IncompleteFormat);
    assert_eq!(error.index.0, 2);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
