//! Instrumentation point literal for table primitive operations.

/// Point recorded when constructing a byte span.
pub(super) const BYTE_SPAN_POINT: &[u8] = b"table.byte_span";
