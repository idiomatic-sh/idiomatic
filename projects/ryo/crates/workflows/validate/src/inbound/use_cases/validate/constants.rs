//! Stable measuring-point, verdict-outcome, and source-identity spellings for `validate`.

/// Canonical source id assigned to an anonymous standalone query root.
pub(super) const ANONYMOUS_SOURCE: &[u8] = b"<query>";

/// Measuring point covering the whole `validate` call.
pub(super) const POINT_VALIDATE: &[u8] = b"validate.validate";

/// Measuring point covering `LanguagePort::kind_vocabularies`.
pub(super) const POINT_KINDS: &[u8] = b"validate.validate.kinds";

/// Measuring point covering `CheckOutboundPort::check`.
pub(super) const POINT_CHECK: &[u8] = b"validate.validate.check";

/// Measuring point covering `JudgeOutboundPort::judge`.
pub(super) const POINT_JUDGE: &[u8] = b"validate.validate.judge";

/// Measuring point covering `CheckOutboundPort::locate`.
pub(super) const POINT_LOCATE: &[u8] = b"validate.validate.locate";

/// Measuring point covering `CheckOutboundPort::summary`.
pub(super) const POINT_SUMMARY: &[u8] = b"validate.validate.summary";

/// Verdict outcome recorded when validation succeeds.
pub(super) const OUTCOME_VALID: &[u8] = b"valid";

/// Verdict outcome recorded when syntax, declaration, or typed checks refuse the query.
pub(super) const OUTCOME_REFUSED: &[u8] = b"refused";

/// Verdict outcome recorded when lowering or admission refuses a checked query.
pub(super) const OUTCOME_UNCOMPILABLE: &[u8] = b"uncompilable";

/// Verdict outcome recorded when the query compares an unrecognized syntax kind.
pub(super) const OUTCOME_UNKNOWN_KIND: &[u8] = b"unknown_kind";

/// Resolve explicit and linked named schemas for one query.
pub(super) const POINT_DECLARATIONS: &[u8] = b"validate.declarations";
