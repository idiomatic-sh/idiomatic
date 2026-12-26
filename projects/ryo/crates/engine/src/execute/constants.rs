//! Point name constants for canonical execution instrumentation.

/// Point name recorded when executing a program without profiling counters.
pub(crate) const EXECUTE_POINT: &[u8] = b"engine.execute";

/// Point name recorded when executing a program with profiling counters.
pub(crate) const EXECUTE_PROFILED_POINT: &[u8] = b"engine.execute_profiled";
