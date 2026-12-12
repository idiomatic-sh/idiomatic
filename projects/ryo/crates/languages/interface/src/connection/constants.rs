//! Stable text constants and package version macro for `connection`.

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

/// Canonical `RenderReason` code returned by the wrapper when a language does not support syntax rendering.
pub const UNRENDERED_LANGUAGE_REASON: u8 = 24;

/// Expands to the calling language crate's `CARGO_PKG_VERSION`.
#[doc(hidden)]
#[macro_export]
macro_rules! language_crate_version {
    () => {
        ::core::env!("CARGO_PKG_VERSION")
    };
}
