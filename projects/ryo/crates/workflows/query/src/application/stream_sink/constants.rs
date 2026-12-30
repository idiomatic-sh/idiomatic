//! Instrumentation point literals for per-file streaming hit-sink operations.

/// Closed instrumentation point recorded when finalizing one streaming file's hit sink.
pub(super) const STREAM_SINK_POINT: &str = "query.stream_sink";

/// Closed instrumentation point recorded when forwarding one bounded mid-file hit chunk.
pub(super) const STREAM_SINK_CHUNK_POINT: &str = "query.stream_sink_chunk";
