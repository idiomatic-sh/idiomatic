//! Named fixture constants used by the shared binding contract harness.

/// Blank canonical rule identifier used to prove refusal.
pub(super) const BLANK_RULE_NAME: &str = "   ";
/// Sample canonical rule identifier used in contract checks.
pub(super) const SAMPLE_RULE_NAME: &str = "r0";
/// Sample logical module path used in contract checks.
pub(super) const SAMPLE_MODULE_PATH: &str = "rule.ext";
/// Sample parameter key duplicated in refusal checks.
pub(super) const SAMPLE_PARAM_KEY: &str = "k";
/// Empty source text supplied to input-refusal checks.
pub(super) const EMPTY_SOURCE: &str = "";
