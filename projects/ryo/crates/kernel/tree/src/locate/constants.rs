//! Instrumentation names and scratch caps owned by the coordinate service.

/// UTF-8 bytes naming the file-reset point.
pub(super) const NEXT_FILE_NAME: &[u8; 21] = b"tree.locate.next_file";
/// UTF-8 bytes naming the line-starts indexing point.
pub(super) const LINE_STARTS_NAME: &[u8; 23] = b"tree.locate.line_starts";
/// Soft line-offset capacity retained in `LocateService` between files (`4096 × 4 B = 16 KiB`).
pub(super) const SOFT_CAP_LINE_OFFSETS: usize = 4_096;
