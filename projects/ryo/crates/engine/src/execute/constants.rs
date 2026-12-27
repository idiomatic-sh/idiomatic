//! Point name constants for canonical execution instrumentation.

/// Point name recorded when executing a program without profiling counters.
pub(crate) const EXECUTE_POINT: &[u8] = b"engine.execute";

/// Point name recorded when executing a program with profiling counters.
pub(crate) const EXECUTE_PROFILED_POINT: &[u8] = b"engine.execute_profiled";

/// Point name recorded when extracting Stage-1 summary rows.
pub(crate) const EXTRACT_ROWS_POINT: &[u8] = b"engine.extract_rows";

/// Point name recorded when executing ordinary matching and optional Stage-1 extraction in one session.
pub(crate) const EXECUTE_AND_EXTRACT_POINT: &[u8] = b"engine.execute_and_extract";
