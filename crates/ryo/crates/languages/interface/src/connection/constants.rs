//! Stable text constants, measuring names, and package version macro for `connection`.

use instrumentation::{CountName, OutcomeName, count_literal, outcome_literal};

/// Query vocabulary spelling for `DiagnosticPhase::Parse`.
pub(super) const PHASE_PARSE: &[u8] = b"parse";

/// Query vocabulary spelling for `DiagnosticPhase::Validation`.
pub(super) const PHASE_VALIDATION: &[u8] = b"validation";

/// Query vocabulary spelling for `TreeImpact::Preserved`.
pub(super) const IMPACT_PRESERVED: &[u8] = b"preserved";

/// Query vocabulary spelling for `TreeImpact::LexicallyComplete`.
pub(super) const IMPACT_LEXICALLY_COMPLETE: &[u8] = b"lexically-complete";

/// Query vocabulary spelling for `TreeImpact::Incomplete`.
pub(super) const IMPACT_INCOMPLETE: &[u8] = b"incomplete";

/// Outcome recorded when a catalog relation fill writes rows (complete or partial).
pub(super) const OUTCOME_WRITTEN: OutcomeName = outcome_literal(b"written");

/// Outcome recorded when a catalog relation fill is refused as absent.
pub(super) const OUTCOME_ABSENT: OutcomeName = outcome_literal(b"absent");

/// Measurement count name for written rows of a catalog relation fill.
pub(super) const COUNT_ROWS: CountName = count_literal(b"rows");

/// Measurement count name for requested named file-scope relations.
pub(super) const COUNT_RELATIONS: CountName = count_literal(b"relations");

/// Expands to the calling language crate's `CARGO_PKG_VERSION`.
#[doc(hidden)]
#[macro_export]
macro_rules! language_crate_version {
    () => {
        ::core::env!("CARGO_PKG_VERSION")
    };
}
