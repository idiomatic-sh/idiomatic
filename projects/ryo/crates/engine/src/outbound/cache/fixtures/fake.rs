//! In-memory fake implementation of `CacheOutboundPort` for unit testing.

use super::super::errors::CacheError;
use super::super::interface::CacheOutboundPort;
use super::super::types::{
    BatchToken, CacheBatchOpened, CacheByteCount, CacheDomainBounds, CacheEntryPath, CacheKey,
    CacheOpenRequest, CacheOpenStatus, CacheProbe, CacheProgramDigest, CacheReplayStep,
    CachedOutcome, DiskSourceFile, ReplayToken, SpillToken, StreamSpillCommit,
};
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Stored program cache table inside [`CacheFake`].
type ProgramStore = BTreeMap<CacheProgramDigest, BTreeMap<CacheKey, CachedOutcome>>;

/// Active in-memory batch session held inside [`CacheFake`].
struct FakeBatchState {
    /// Whether caching is enabled.
    active: Flag,
    /// Program digest targeted by this session.
    fingerprint: CacheProgramDigest,
    /// Domain bounds enforced on recorded hits.
    domain: CacheDomainBounds,
    /// Snapshot of existing entries at open time.
    snapshot: BTreeMap<CacheKey, CachedOutcome>,
    /// Staged updates written during this session.
    pending: BTreeMap<CacheKey, CachedOutcome>,
    /// Open pull-based replay cursors.
    replays: BTreeMap<ReplayToken, CachedOutcome>,
    /// Open temporary hit-spill buffers.
    spills: BTreeMap<SpillToken, Vec<DirectHit>>,
}

/// In-memory fake implementing [`CacheOutboundPort`].
pub(crate) struct CacheFake {
    /// Whether this fake simulates an active cache or disabled cache.
    active: Flag,
    /// Persisted program tables keyed by program digest.
    tables: Arc<Mutex<ProgramStore>>,
    /// Active open batch sessions keyed by [`BatchToken`].
    sessions: Mutex<BTreeMap<BatchToken, FakeBatchState>>,
    /// Monotonic token generator for batches, replays, and spills.
    next_id: AtomicU64,
}

impl CacheFake {
    /// Create an enabled in-memory warm-cache fake.
    pub(crate) fn enabled() -> Self {
        Self {
            active: Flag::Raised,
            tables: Arc::new(Mutex::new(BTreeMap::new())),
            sessions: Mutex::new(BTreeMap::new()),
            next_id: AtomicU64::new(1_u64),
        }
    }

    /// Create a disabled warm-cache fake.
    pub(crate) fn disabled() -> Self {
        Self {
            active: Flag::Lowered,
            tables: Arc::new(Mutex::new(BTreeMap::new())),
            sessions: Mutex::new(BTreeMap::new()),
            next_id: AtomicU64::new(1_u64),
        }
    }

    /// Allocate the next unique opaque identifier.
    fn alloc_id(&self) -> u64 {
        self.next_id.fetch_add(1_u64, Ordering::Relaxed)
    }
}

impl CacheOutboundPort for CacheFake {
    fn open_batch(&self, request: CacheOpenRequest) -> Result<CacheBatchOpened, CacheError> {
        let token = BatchToken(self.alloc_id());
        if self.active == Flag::Lowered {
            self.sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(
                    token,
                    FakeBatchState {
                        active: Flag::Lowered,
                        fingerprint: request.fingerprint,
                        domain: request.domain,
                        snapshot: BTreeMap::new(),
                        pending: BTreeMap::new(),
                        replays: BTreeMap::new(),
                        spills: BTreeMap::new(),
                    },
                );
            return Ok(CacheBatchOpened {
                token,
                status: CacheOpenStatus::Disabled,
                active: Flag::Lowered,
            });
        }
        let store = self.tables.lock().unwrap_or_else(PoisonError::into_inner);
        let (status, snapshot) = match store.get(&request.fingerprint) {
            Some(existing) => (CacheOpenStatus::Loaded, existing.clone()),
            None => (CacheOpenStatus::Created, BTreeMap::new()),
        };
        drop(store);
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                token,
                FakeBatchState {
                    active: Flag::Raised,
                    fingerprint: request.fingerprint,
                    domain: request.domain,
                    snapshot,
                    pending: BTreeMap::new(),
                    replays: BTreeMap::new(),
                    spills: BTreeMap::new(),
                },
            );
        Ok(CacheBatchOpened {
            token,
            status,
            active: Flag::Raised,
        })
    }

    fn probe(&self, batch: BatchToken, key: &CacheKey) -> Result<CacheProbe, CacheError> {
        let guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get(&batch) else {
            return Err(CacheError::ReadIo);
        };
        if state.active == Flag::Lowered {
            return Ok(CacheProbe::Miss);
        }
        let found = state.pending.get(key).or_else(|| state.snapshot.get(key));
        Ok(match found {
            Some(outcome) => {
                let (hits, diags) = match outcome {
                    CachedOutcome::Accepted { hits, diagnostics }
                    | CachedOutcome::Rejected { hits, diagnostics } => {
                        (hits.len(), diagnostics.len())
                    }
                };
                let est = hits
                    .saturating_mul(size_of::<DirectHit>())
                    .saturating_add(diags.saturating_mul(size_of::<ByteSpan>()));
                CacheProbe::Hit {
                    estimated_decode_bytes: CacheByteCount(u64::try_from(est).unwrap_or(u64::MAX)),
                }
            }
            None => CacheProbe::Miss,
        })
    }

    fn open_replay(&self, batch: BatchToken, key: &CacheKey) -> Result<ReplayToken, CacheError> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get_mut(&batch) else {
            return Err(CacheError::ReadIo);
        };
        let Some(outcome) = state
            .pending
            .get(key)
            .or_else(|| state.snapshot.get(key))
            .cloned()
        else {
            return Err(CacheError::ReadIo);
        };
        let token = ReplayToken(self.alloc_id());
        state.replays.insert(token, outcome);
        Ok(token)
    }

    fn next_replay_step(
        &self,
        batch: BatchToken,
        replay: ReplayToken,
    ) -> Result<CacheReplayStep, CacheError> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get_mut(&batch) else {
            return Err(CacheError::ReadIo);
        };
        let Some(outcome) = state.replays.remove(&replay) else {
            return Err(CacheError::ReadIo);
        };
        let (acceptance, hits, diagnostics) = match outcome {
            CachedOutcome::Accepted { hits, diagnostics } => (
                SyntaxAcceptance::Accepted,
                hits.to_vec(),
                diagnostics.to_vec(),
            ),
            CachedOutcome::Rejected { hits, diagnostics } => (
                SyntaxAcceptance::Rejected,
                hits.to_vec(),
                diagnostics.to_vec(),
            ),
        };
        Ok(CacheReplayStep::Complete {
            acceptance,
            tail_hits: hits,
            diagnostics,
        })
    }

    fn begin_hit_spill(
        &self,
        batch: BatchToken,
        source_len: CacheByteCount,
    ) -> Result<SpillToken, CacheError> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        if state.active == Flag::Lowered || source_len.0 == u64::MAX {
            return Err(CacheError::WriteIo);
        }
        let token = SpillToken(self.alloc_id());
        state.spills.insert(token, Vec::new());
        Ok(token)
    }

    fn append_spill_hits(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        hits: &[DirectHit],
    ) -> Result<(), CacheError> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        let Some(buf) = state.spills.get_mut(&spill) else {
            return Err(CacheError::WriteIo);
        };
        buf.extend_from_slice(hits);
        Ok(())
    }

    fn commit_hit_spill(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        commit: StreamSpillCommit,
    ) -> Result<(), CacheError> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        let Some(hits_vec) = state.spills.remove(&spill) else {
            return Err(CacheError::WriteIo);
        };
        let hits: Arc<[DirectHit]> = Arc::from(hits_vec);
        let diagnostics: Arc<[ByteSpan]> = Arc::from(commit.diagnostics);
        let outcome = match commit.acceptance {
            SyntaxAcceptance::Accepted => CachedOutcome::Accepted { hits, diagnostics },
            SyntaxAcceptance::Rejected => CachedOutcome::Rejected { hits, diagnostics },
            SyntaxAcceptance::Undetermined => return Err(CacheError::Corrupt),
        };
        state.pending.insert(commit.key, outcome);
        Ok(())
    }

    fn discard_hit_spill(&self, batch: BatchToken, spill: SpillToken) {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(state) = guard.get_mut(&batch) {
            drop(state.spills.remove(&spill));
        }
    }

    fn record_outcome(
        &self,
        batch: BatchToken,
        key: CacheKey,
        outcome: &CachedOutcome,
    ) -> Result<(), CacheError> {
        let mut guard = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = guard.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        let hits = match outcome {
            CachedOutcome::Accepted { hits, .. } | CachedOutcome::Rejected { hits, .. } => hits,
        };
        for hit in hits.iter() {
            if hit.rule.0 >= state.domain.rule_count.0 {
                return Err(CacheError::Corrupt);
            }
        }
        state.pending.insert(key, outcome.clone());
        Ok(())
    }

    fn flush_batch(&self, batch: BatchToken) -> Result<(), CacheError> {
        let Some(state) = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&batch)
        else {
            return Ok(());
        };
        if state.active == Flag::Lowered || state.pending.is_empty() {
            return Ok(());
        }
        let mut store = self.tables.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = store.entry(state.fingerprint).or_default();
        for (key, outcome) in state.pending {
            entry.retain(|existing, _| existing.path != key.path);
            entry.insert(key, outcome);
        }
        Ok(())
    }

    fn discard_batch(&self, batch: BatchToken) {
        if self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&batch)
            .is_some()
        {
            // Dropped open session state cleanly.
        }
    }

    fn read_disk_source(
        &self,
        root: &Path,
        relative: &CacheEntryPath,
    ) -> Result<DiskSourceFile, CacheError> {
        if root.as_os_str().is_empty() && relative.0.is_empty() {
            return Err(CacheError::ReadIo);
        }
        Err(CacheError::ReadIo)
    }

    fn stat_disk_bytes(&self, root: &Path, relative: &CacheEntryPath) -> CacheByteCount {
        if root.as_os_str().is_empty() && relative.0.is_empty() {
            return CacheByteCount(0_u64);
        }
        CacheByteCount(0_u64)
    }
}
