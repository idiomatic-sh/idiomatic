//! Parser-owned identifier for a diagnostic without explicit metadata.
use crate::tree_read::{service::diagnostic_code_literal, types::DiagnosticCode};
/// Stable fallback diagnostic code used by the plain parser reporting operation.
pub(super) const UNSPECIFIED: DiagnosticCode = diagnostic_code_literal(b"unspecified");
