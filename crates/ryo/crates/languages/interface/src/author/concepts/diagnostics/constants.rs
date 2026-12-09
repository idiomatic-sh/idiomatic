//! Stable diagnostic code fallback and query vocabulary names.

use ryo_tree::DiagnosticCode;

/// The code of a diagnostic reported without a narrower stable identifier.
pub(crate) const UNSPECIFIED_CODE: DiagnosticCode =
    ryo_tree::tree_read::service::diagnostic_code_literal(b"unspecified");

/// Query name of the parse diagnostic phase.
#[cfg(test)]
pub(crate) const PARSE_PHASE: &str = "parse";

/// Query name of the validation diagnostic phase.
#[cfg(test)]
pub(crate) const VALIDATION_PHASE: &str = "validation";

/// Query name of a diagnostic that leaves the tree complete.
#[cfg(test)]
pub(crate) const PRESERVED_IMPACT: &str = "preserved";

/// Query name of a diagnostic that leaves tokens complete to end of file.
#[cfg(test)]
pub(crate) const LEXICALLY_COMPLETE_IMPACT: &str = "lexically-complete";

/// Query name of a diagnostic that leaves the tree incomplete.
#[cfg(test)]
pub(crate) const INCOMPLETE_IMPACT: &str = "incomplete";
