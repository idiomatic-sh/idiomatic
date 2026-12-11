//! Parser-owned identifier and scratch shrink caps for the tree writer.
use crate::tree_read::{service::diagnostic_code_literal, types::DiagnosticCode};
/// Stable fallback diagnostic code used by the plain parser reporting operation.
pub(super) const UNSPECIFIED: DiagnosticCode = diagnostic_code_literal(b"unspecified");
/// Soft element capacity retained in per-element `FileTree` columns between files.
pub(super) const SOFT_CAP_ELEMENTS: usize = 16_384;
/// Soft capacity retained in `ElementSets` (`64 B` per element) between files.
pub(super) const SOFT_CAP_SETS: usize = 4_096;
/// Soft capacity retained in decoded token record buffers between files.
pub(super) const SOFT_CAP_DECODED: usize = 4_096;
/// Soft byte capacity retained in the shared parser text arena between files.
pub(super) const SOFT_CAP_TEXT_BYTES: usize = 64 * 1024;
/// Soft capacity retained in sparse auxiliary tree vectors between files.
pub(super) const SOFT_CAP_SPARSE: usize = 1_024;
/// Soft capacity retained per field posting bucket between files.
pub(super) const SOFT_CAP_FIELD_BUCKET: usize = 4_096;
