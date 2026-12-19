//! Wire codes shared with parsers and table queries.
use super::types::DiagnosticCode;
/// Stable identifier for `tree.read.offset_index`.
pub(super) const OFFSET_INDEX: &[u8; 22] = b"tree.read.offset_index";
/// Stable identifier for `tree.numbering.postings`.
pub(super) const POSTINGS: &[u8; 23] = b"tree.numbering.postings";
/// Stable identifier for `tree.write.present`.
pub(super) const PRESENT: &[u8; 18] = b"tree.write.present";
/// Stable identifier for `tree.text.property`.
pub(super) const PROPERTY: &[u8; 18] = b"tree.text.property";

/// Stable fallback diagnostic code used by the plain parser reporting operation.
pub(super) const UNSPECIFIED: DiagnosticCode = DiagnosticCode("unspecified");
/// Soft element capacity retained in per-element `FileTree` columns between files.
pub(crate) const SOFT_CAP_ELEMENTS: usize = 16_384;
/// Soft capacity retained in `ElementSets` (`64 B` per element) between files.
pub(crate) const SOFT_CAP_SETS: usize = 4_096;
/// Soft capacity retained in decoded token record buffers between files.
pub(crate) const SOFT_CAP_DECODED: usize = 4_096;
/// Soft byte capacity retained in the shared parser text arena between files.
pub(crate) const SOFT_CAP_TEXT_BYTES: usize = 64 * 1024;
/// Soft capacity retained in sparse auxiliary tree vectors between files.
pub(crate) const SOFT_CAP_SPARSE: usize = 1_024;
/// Soft capacity retained per field posting bucket between files.
pub(crate) const SOFT_CAP_FIELD_BUCKET: usize = 4_096;
/// Maximum number of reusable posting buffer sets retained in the shared lookup pool.
pub(crate) const POSTING_POOL_LIMIT: usize = 16;
/// Stable identifier for the creation of a fresh tree.
pub(super) const EMPTY: &[u8; 16] = b"tree.trees.empty";

/// Charge only the first request for a file’s root list.
pub(super) const ATTACHED_ROOTS: &[u8; 24] = b"tree.read.attached_roots";
