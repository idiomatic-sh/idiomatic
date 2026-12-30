//! Plain data types exchanged across `StreamSinkServicePort`.

use super::constants::{STREAM_SINK_CHUNK_POINT, STREAM_SINK_POINT};
use crate::outbound::cache::types::{BatchToken, CacheKey};
use instrumentation::PointName;
use ryo_language::{ByteSpan, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;

/// Zero-based file index attached to mid-file streaming hit chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StreamFileIndex(pub(crate) usize);

/// Warm-cache session state supplied when starting one streaming file walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StreamCacheSession {
    /// Warm caching is disabled for this batch.
    Disabled,
    /// Warm caching is active under `BatchToken`.
    Active(BatchToken),
}

/// Optional content-addressed cache key supplied when finalizing a completed streaming file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StreamCommitKey {
    /// Warm caching is disabled for this file.
    Disabled,
    /// Warm caching is active under this verified key.
    Enabled(CacheKey),
}

/// Completion payload passed to `StreamSinkServicePort::finish_file`.
#[derive(Debug)]
pub(crate) struct StreamCommitInput<'a> {
    /// Content-addressed key when warm caching is active.
    pub(crate) key: StreamCommitKey,
    /// Honest syntax acceptance verdict.
    pub(crate) acceptance: SyntaxAcceptance,
    /// Remaining tail hits not yet streamed in earlier chunks.
    pub(crate) tail_hits: &'a [DirectHit],
    /// Collected parser or semantic diagnostics.
    pub(crate) diagnostics: &'a [ByteSpan],
}

/// Closed instrumentation point vocabulary for per-file streaming hit-sink operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamSinkPoint {
    /// Forward one bounded mid-file hit chunk.
    OnHits,
    /// Finalize per-file mid-walk hit streaming and commit any warm-cache entry.
    FinishFile,
}

impl From<StreamSinkPoint> for PointName {
    fn from(point: StreamSinkPoint) -> Self {
        match point {
            StreamSinkPoint::OnHits => {
                instrumentation::point_literal(STREAM_SINK_CHUNK_POINT.as_bytes())
            }
            StreamSinkPoint::FinishFile => {
                instrumentation::point_literal(STREAM_SINK_POINT.as_bytes())
            }
        }
    }
}
