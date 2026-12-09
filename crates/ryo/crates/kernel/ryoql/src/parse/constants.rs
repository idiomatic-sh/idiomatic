//! Names reported by the parse service.

/// Instrumentation count for `rows_in`.
pub(super) const ROWS_IN_COUNT: instrumentation::CountName =
    instrumentation::count_literal(b"rows_in");
/// Instrumentation count for `rows_out`.
pub(super) const ROWS_OUT_COUNT: instrumentation::CountName =
    instrumentation::count_literal(b"rows_out");
/// Instrumentation outcome for `parsed`.
pub(super) const PARSED_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"parsed");
/// Instrumentation outcome for `unread`.
pub(super) const UNREAD_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"unread");

/// Byte spelling of `ryoql.parse.modules`.
pub(super) const PARSE_MODULES_NAME: &[u8; 19] = b"ryoql.parse.modules";
/// Byte spelling of `ryoql.parse.rules`.
pub(super) const PARSE_RULES_NAME: &[u8; 17] = b"ryoql.parse.rules";
/// Byte spelling of `ryoql.syntax.read`.
pub(super) const SYNTAX_READ_NAME: &[u8; 17] = b"ryoql.syntax.read";
/// Byte spelling of `ryoql.syntax.fragment`.
pub(super) const SYNTAX_FRAGMENT_NAME: &[u8; 21] = b"ryoql.syntax.fragment";
/// Byte spelling of `ryoql.syntax.bundle`.
pub(super) const SYNTAX_BUNDLE_NAME: &[u8; 19] = b"ryoql.syntax.bundle";
/// Byte spelling of `ryoql.syntax.root`.
pub(super) const SYNTAX_ROOT_NAME: &[u8; 17] = b"ryoql.syntax.root";
/// Byte spelling of `ryoql.check`.
pub(super) const CHECK_NAME: &[u8; 11] = b"ryoql.check";
/// Byte spelling of `ryoql.check.parsed`.
pub(super) const CHECK_PARSED_NAME: &[u8; 18] = b"ryoql.check.parsed";
/// Byte spelling of `ryoql.check.link`.
pub(super) const CHECK_LINK_NAME: &[u8; 16] = b"ryoql.check.link";
/// Byte spelling of `ryoql.check.inputs`.
pub(super) const CHECK_INPUTS_NAME: &[u8; 18] = b"ryoql.check.inputs";
/// Byte spelling of `ryoql.check.validate`.
pub(super) const CHECK_VALIDATE_NAME: &[u8; 20] = b"ryoql.check.validate";
/// Byte spelling of `ryoql.check.locate`.
pub(super) const CHECK_LOCATE_NAME: &[u8; 18] = b"ryoql.check.locate";
/// Byte spelling of `ryoql.check.summary`.
pub(super) const CHECK_SUMMARY_NAME: &[u8; 19] = b"ryoql.check.summary";
