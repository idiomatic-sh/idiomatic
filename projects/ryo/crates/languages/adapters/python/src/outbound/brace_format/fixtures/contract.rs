//! Every brace parser preserves nested fields and distinguishes malformed input.
use super::super::interface::BraceFormatOutboundPort;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::{BraceFormatError, BraceFormatResult};

/// Check nested format fields, escaped text and an unclosed field.
pub(crate) fn check(adapter: &impl BraceFormatOutboundPort) {
    let BraceFormatResult::Parsed(parsed) = adapter.parse(FormatInput("{{}} {x:{width}}")) else {
        panic!("a valid nested field must parse");
    };
    assert_eq!(parsed.fields.len(), 2);
    assert_eq!(parsed.keyword_count.0, 2);
    assert_eq!(parsed.nested_field_count.0, 1);
    assert!(matches!(
        adapter.parse(FormatInput("{x")),
        BraceFormatResult::Malformed(BraceFormatError::UnmatchedBracket)
    ));
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
