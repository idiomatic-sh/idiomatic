//! Application service forwarding mid-file hit chunks to cache spills and caller sink callbacks.

use super::constants::MAX_STREAM_CHUNK_HITS;
use super::errors::StreamSinkError;
use super::interface::StreamSinkServicePort;
use super::types::{
    StreamCacheSession, StreamCommitInput, StreamCommitKey, StreamFileIndex, StreamSinkPoint,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BatchToken, CacheByteCount, CachedOutcome, SpillToken, StreamSpillCommit,
};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, SyntaxAcceptance};
use ryo_operators::direct_match::interface::DirectHitSinkServicePort;
use ryo_operators::direct_match::schema::DirectHit;
use std::mem;
use std::sync::Arc;

/// Active per-file hit-spill state tracked across mid-file streaming chunks.
enum ActiveSpillState {
    /// Warm caching is disabled for this file.
    Disabled,
    /// Warm caching is active under `BatchToken`, with no hit-spill stream opened yet.
    Idle(BatchToken),
    /// Warm caching is active and mid-file chunks are spilling into `spill`.
    Open {
        /// Owning batch session token.
        token: BatchToken,
        /// Active temporary hit-spill token.
        spill: SpillToken,
    },
}

/// First fatal error captured while streaming mid-file chunks.
enum StreamSinkFailure {
    /// No failure observed for the active file.
    Clear,
    /// Mid-file cache spill or caller sink failure.
    Failed(StreamSinkError),
}

/// Per-worker service implementing [`DirectHitSinkServicePort`] and [`StreamSinkServicePort`].
pub(super) struct StreamSinkService<C, F, I> {
    /// Shared warm-cache outbound port for lazy mega-hit spilling.
    cache: C,
    /// Caller-provided chunk forwarding callback wired at composition.
    on_chunk: F,
    /// Performance instrumentation recorder bound at construction.
    instruments: I,
    /// Zero-based index of the file currently being walked.
    file_index: StreamFileIndex,
    /// Exact source byte length of the active file.
    source_len: CacheByteCount,
    /// Active cache spill state for the active file.
    spill: ActiveSpillState,
    /// First fatal error captured during mid-file chunk callbacks.
    failure: StreamSinkFailure,
}

impl<C, F, I: Instruments> StreamSinkService<C, F, I> {
    /// Construct an idle per-worker streaming hit sink bound to `cache`, `on_chunk`, and `instruments`.
    pub(super) const fn new(cache: C, on_chunk: F, instruments: I) -> Self {
        Self {
            cache,
            on_chunk,
            instruments,
            file_index: StreamFileIndex(0_usize),
            source_len: CacheByteCount(0_u64),
            spill: ActiveSpillState::Disabled,
            failure: StreamSinkFailure::Clear,
        }
    }
}

impl<C, F, I> DirectHitSinkServicePort for StreamSinkService<C, F, I>
where
    C: CacheOutboundPort,
    F: Fn(StreamFileIndex, &[DirectHit]) -> Result<(), StreamSinkError> + Send,
    I: Instruments + Send + Sync,
{
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        if hits.is_empty() {
            return Ok(());
        }
        let start = self
            .instruments
            .enter(PointName::from(StreamSinkPoint::OnHits));
        let spill_res = match self.spill {
            ActiveSpillState::Disabled => Ok(()),
            ActiveSpillState::Idle(token) => self
                .cache
                .begin_hit_spill(token, self.source_len)
                .and_then(|spill| {
                    self.spill = ActiveSpillState::Open { token, spill };
                    self.cache.append_spill_hits(token, spill, hits)
                }),
            ActiveSpillState::Open { token, spill } => {
                self.cache.append_spill_hits(token, spill, hits)
            }
        };
        let verdict = if let Err(err) = spill_res {
            self.failure = StreamSinkFailure::Failed(StreamSinkError::Cache(err));
            Err(WalkError::Library)
        } else {
            let mut chunk_verdict = Ok(());
            for chunk in hits.chunks(MAX_STREAM_CHUNK_HITS) {
                if let Err(err) = (self.on_chunk)(self.file_index, chunk) {
                    self.failure = StreamSinkFailure::Failed(err);
                    chunk_verdict = Err(WalkError::Library);
                    break;
                }
            }
            chunk_verdict
        };
        self.instruments.leave(start, &[]);
        verdict
    }
}

impl<C, F, I> StreamSinkServicePort for StreamSinkService<C, F, I>
where
    C: CacheOutboundPort,
    F: Fn(StreamFileIndex, &[DirectHit]) -> Result<(), StreamSinkError> + Send,
    I: Instruments + Send + Sync,
{
    fn begin_file(
        &mut self,
        file_index: StreamFileIndex,
        source_len: CacheByteCount,
        cache_session: StreamCacheSession,
    ) {
        self.file_index = file_index;
        self.source_len = source_len;
        self.spill = match cache_session {
            StreamCacheSession::Disabled => ActiveSpillState::Disabled,
            StreamCacheSession::Active(token) => ActiveSpillState::Idle(token),
        };
        self.failure = StreamSinkFailure::Clear;
    }

    fn finish_file(&mut self, commit: StreamCommitInput<'_>) -> Result<(), StreamSinkError> {
        let start = self
            .instruments
            .enter(PointName::from(StreamSinkPoint::FinishFile));
        let spill = mem::replace(&mut self.spill, ActiveSpillState::Disabled);
        let verdict = match mem::replace(&mut self.failure, StreamSinkFailure::Clear) {
            StreamSinkFailure::Failed(err) => {
                if let ActiveSpillState::Open {
                    token,
                    spill: handle,
                } = spill
                {
                    self.cache.discard_hit_spill(token, handle);
                }
                Err(err)
            }
            StreamSinkFailure::Clear => match (spill, commit.key) {
                (
                    ActiveSpillState::Open {
                        token,
                        spill: handle,
                    },
                    StreamCommitKey::Enabled(cache_key),
                ) => {
                    let append_res = if commit.tail_hits.is_empty() {
                        Ok(())
                    } else {
                        self.cache
                            .append_spill_hits(token, handle, commit.tail_hits)
                    };
                    let res = match append_res {
                        Ok(()) => self.cache.commit_hit_spill(
                            token,
                            handle,
                            StreamSpillCommit {
                                key: cache_key,
                                acceptance: commit.acceptance,
                                diagnostics: commit.diagnostics.to_vec(),
                            },
                        ),
                        Err(err) => {
                            self.cache.discard_hit_spill(token, handle);
                            Err(err)
                        }
                    };
                    res.map_err(StreamSinkError::Cache)
                }
                (ActiveSpillState::Idle(token), StreamCommitKey::Enabled(cache_key)) => {
                    let hits: Arc<[DirectHit]> = Arc::from(commit.tail_hits);
                    let diags: Arc<[ByteSpan]> = Arc::from(commit.diagnostics);
                    let cached = match commit.acceptance {
                        SyntaxAcceptance::Accepted => CachedOutcome::Accepted {
                            hits,
                            diagnostics: diags,
                        },
                        SyntaxAcceptance::Rejected | SyntaxAcceptance::Undetermined => {
                            CachedOutcome::Rejected {
                                hits,
                                diagnostics: diags,
                            }
                        }
                    };
                    self.cache
                        .record_outcome(token, cache_key, &cached)
                        .map_err(StreamSinkError::Cache)
                }
                (ActiveSpillState::Disabled, StreamCommitKey::Disabled) => Ok(()),
                (
                    ActiveSpillState::Open {
                        token,
                        spill: handle,
                    },
                    StreamCommitKey::Disabled,
                ) => {
                    self.cache.discard_hit_spill(token, handle);
                    Err(StreamSinkError::Cache(CacheError::WriteIo))
                }
                (ActiveSpillState::Idle(_), StreamCommitKey::Disabled)
                | (ActiveSpillState::Disabled, StreamCommitKey::Enabled(_)) => {
                    Err(StreamSinkError::Cache(CacheError::WriteIo))
                }
            },
        };
        self.instruments.leave(start, &[]);
        verdict
    }

    fn abort_file(&mut self) -> Result<(), StreamSinkError> {
        if let ActiveSpillState::Open {
            token,
            spill: handle,
        } = mem::replace(&mut self.spill, ActiveSpillState::Disabled)
        {
            self.cache.discard_hit_spill(token, handle);
        }
        match mem::replace(&mut self.failure, StreamSinkFailure::Clear) {
            StreamSinkFailure::Clear => Ok(()),
            StreamSinkFailure::Failed(err) => Err(err),
        }
    }
}
