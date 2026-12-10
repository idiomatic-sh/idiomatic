//! Instrumentation names owned by the coordinate service.

/// UTF-8 bytes naming the file-reset point.
pub(super) const NEXT_FILE_NAME: &[u8; 21] = b"tree.locate.next_file";
/// UTF-8 bytes naming the line-starts indexing point.
pub(super) const LINE_STARTS_NAME: &[u8; 23] = b"tree.locate.line_starts";
