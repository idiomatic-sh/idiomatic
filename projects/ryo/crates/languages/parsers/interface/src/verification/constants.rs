//! Private resilience fixtures and instrumentation point names for parser invariant verification.

/// Built-in edge-case inputs checked for zero-panic resilience and valid UTF-8 error spans.
pub(super) const RESILIENCE_INPUTS: [&str; 5] =
    ["", "\0", "\0\0\0", "\"unclosed\0utf8\u{1F680}", "\u{FEFF}"];

/// Instrumentation point name for [`super::service::VerificationService`] full verification.
pub(super) const CHECK_PARSER_INVARIANTS_POINT: &str =
    "ryo_parser::verification::service::VerificationService.check_parser_invariants";

/// Instrumentation point name for [`super::service::VerificationService`] deep valid probe.
pub(super) const CHECK_DEEP_VALID_POINT: &str =
    "ryo_parser::verification::service::VerificationService.check_deep_valid";

/// Instrumentation point name for [`super::service::VerificationService`] deep unclosed probe.
pub(super) const CHECK_DEEP_UNCLOSED_POINT: &str =
    "ryo_parser::verification::service::VerificationService.check_deep_unclosed";
