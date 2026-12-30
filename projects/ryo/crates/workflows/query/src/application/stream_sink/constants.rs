//! Instrumentation point literals and chunk bounds for per-file streaming hit-sink operations.

/// Closed instrumentation point recorded when finalizing one streaming file's hit sink.
pub(super) const STREAM_SINK_POINT: &str = "query.stream_sink";

/// Closed instrumentation point recorded when forwarding one bounded mid-file hit chunk.
pub(super) const STREAM_SINK_CHUNK_POINT: &str = "query.stream_sink_chunk";

/// Maximum hits delivered to one caller streaming sink callback per chunk.
pub(super) const MAX_STREAM_CHUNK_HITS: usize = 8192_usize;
