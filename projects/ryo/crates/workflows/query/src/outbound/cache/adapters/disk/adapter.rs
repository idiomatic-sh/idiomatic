//! Packed disk adapter implementing `CacheOutboundPort` with lazy `pread` and atomic merge-flush.

use super::connection::{
    self, CacheFileTarget, DiskBacking, DiskBatchMeta, OwnedReplaySession, OwnedSpillSession,
    PendingStageState, ReplayReaderState, SpillSlot,
};
use super::constants::{
    ACTIVE_CACHE_SESSIONS, DIAG_BYTES, DIAG_CHUNK_COUNT, HIT_BYTES, HIT_CHUNK_COUNT,
    PENDING_SPILL_THRESHOLD, TAG_ACCEPTED, TAG_REJECTED,
};
use super::schemas;
use super::settings::CacheDiskSettings;
use super::types::{
    ActiveCacheSessions, CacheDiskPoint, DiskEntryRef, DiskOffset, OutcomeTag, PendingOutcome,
    RecordCount, SpillFileRef, SpilledRecordCount, StagedEntry, TempFileSeq,
};
use super::writer::{self, AtomicMergeRequest, LazyIndexLoad};
use crate::outbound::cache::constants::REPLAY_STREAM_CHUNK_HITS;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BatchToken, CacheBatchOpened, CacheByteCount, CacheKey, CacheOpenRequest, CacheOpenStatus,
    CacheProbe, CacheReplayStep, CacheStorage, CachedOutcome, ReplayToken, SpillToken,
    StreamSpillCommit,
};
use instrumentation::{Instruments, PointName};
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;
use std::collections::BTreeMap;
use std::fs::File;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

/// Outcome of advancing one pull-based replay cursor step.
enum ReplayAdvance {
    /// Emitted one bounded chunk and retained the cursor for subsequent steps.
    More {
        /// Emitted chunk step.
        step: CacheReplayStep,
        /// Remaining cursor state.
        next: ReplayReaderState,
    },
    /// Emitted final completion step; cursor is exhausted.
    Done(CacheReplayStep),
}

/// Packed disk warm-cache adapter owning its configured storage directory and bounded sessions.
#[derive(Clone, Debug)]
pub(super) struct CacheDiskAdapter<I> {
    /// Backing storage mode and retention limits bound at construction.
    settings: Arc<CacheDiskSettings>,
    /// Bounded concurrent session registry capped by `ACTIVE_CACHE_SESSIONS`.
    sessions: Arc<
        ActiveCacheSessions<
            Arc<DiskBatchMeta>,
            PendingStageState,
            OwnedReplaySession,
            OwnedSpillSession,
        >,
    >,
    /// Performance instrumentation recorder bound at construction.
    instruments: I,
}

impl<I: Instruments + Send + Sync> CacheDiskAdapter<I> {
    /// Construct a packed disk warm-cache adapter with `settings` and `instruments`.
    pub(super) fn new(settings: CacheDiskSettings, instruments: I) -> Self {
        Self {
            settings: Arc::new(settings),
            sessions: Arc::new(ActiveCacheSessions {
                batches: RwLock::new(BTreeMap::new()),
                pending: Mutex::new(BTreeMap::new()),
                replays: Mutex::new(BTreeMap::new()),
                spills: Mutex::new(BTreeMap::new()),
                next_seq: AtomicU64::new(1_u64),
            }),
            instruments,
        }
    }

    /// Allocate the next unique sequence identifier.
    fn next_seq(&self) -> TempFileSeq {
        TempFileSeq(self.sessions.next_seq.fetch_add(1_u64, Ordering::Relaxed))
    }

    /// Clone the open batch metadata handle for `batch`, if active.
    fn lookup_batch(&self, batch: BatchToken) -> Result<Arc<DiskBatchMeta>, CacheError> {
        self.sessions
            .batches
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&batch)
            .cloned()
            .ok_or(CacheError::ReadIo)
    }

    /// Estimate decoded RAM bytes for a single on-disk entry reference.
    fn estimate_entry_bytes(entry_ref: DiskEntryRef) -> CacheByteCount {
        let hit_size = match u64::try_from(size_of::<DirectHit>()) {
            Ok(size) => size,
            Err(_) => u64::MAX,
        };
        let diag_size = match u64::try_from(size_of::<ByteSpan>()) {
            Ok(size) => size,
            Err(_) => u64::MAX,
        };
        let total = u64::from(entry_ref.hit_count.0)
            .saturating_mul(hit_size)
            .saturating_add(u64::from(entry_ref.diag_count.0).saturating_mul(diag_size));
        CacheByteCount(total)
    }

    /// Decode all diagnostic spans for a streaming entry.
    fn read_all_diags(
        file: &File,
        diags_offset: DiskOffset,
        diag_count: RecordCount,
        source_len: CacheByteCount,
    ) -> Result<Vec<ByteSpan>, CacheError> {
        let Ok(total) = usize::try_from(diag_count.0) else {
            return Err(CacheError::LimitExceeded);
        };
        let mut diagnostics = Vec::with_capacity(total);
        let mut diag_buf = [0_u8; DIAG_BYTES * DIAG_CHUNK_COUNT];
        let mut remaining = total;
        let mut offset = diags_offset.0;
        while remaining > 0_usize {
            let batch = remaining.min(DIAG_CHUNK_COUNT);
            let byte_len = batch
                .checked_mul(DIAG_BYTES)
                .ok_or(CacheError::EncodingOverflow)?;
            let slice = diag_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
            schemas::read_exact_at_file(file, DiskOffset(offset), slice)?;
            schemas::decode_diags_into(slice, source_len, &mut diagnostics)?;
            let Ok(added) = u64::try_from(byte_len) else {
                return Err(CacheError::EncodingOverflow);
            };
            offset = offset
                .checked_add(added)
                .ok_or(CacheError::EncodingOverflow)?;
            remaining = remaining.saturating_sub(batch);
        }
        Ok(diagnostics)
    }

    /// Advance one streaming replay cursor by at most `REPLAY_STREAM_CHUNK_HITS`.
    fn advance_replay(state: ReplayReaderState) -> Result<ReplayAdvance, CacheError> {
        match state {
            ReplayReaderState::Ready {
                acceptance,
                hits,
                diagnostics,
            } => Ok(ReplayAdvance::Done(CacheReplayStep::Complete {
                acceptance,
                tail_hits: hits,
                diagnostics,
            })),
            ReplayReaderState::Streaming {
                file,
                source_len,
                domain,
                acceptance,
                hit_offset,
                remaining_hits,
                diags_offset,
                diag_count,
            } => {
                let Ok(mut remaining) = usize::try_from(remaining_hits.0) else {
                    return Err(CacheError::LimitExceeded);
                };
                let mut cur_offset = hit_offset.0;
                let mut chunk_hits = Vec::with_capacity(remaining.min(REPLAY_STREAM_CHUNK_HITS));
                let mut hit_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
                while remaining > 0_usize && chunk_hits.len() < REPLAY_STREAM_CHUNK_HITS {
                    let room = REPLAY_STREAM_CHUNK_HITS.saturating_sub(chunk_hits.len());
                    let batch = remaining.min(HIT_CHUNK_COUNT).min(room);
                    let byte_len = batch
                        .checked_mul(HIT_BYTES)
                        .ok_or(CacheError::EncodingOverflow)?;
                    let slice = hit_buf.get_mut(..byte_len).ok_or(CacheError::Corrupt)?;
                    schemas::read_exact_at_file(&file, DiskOffset(cur_offset), slice)?;
                    schemas::decode_hits_into(slice, domain, source_len, &mut chunk_hits)?;
                    let Ok(added) = u64::try_from(byte_len) else {
                        return Err(CacheError::EncodingOverflow);
                    };
                    cur_offset = cur_offset
                        .checked_add(added)
                        .ok_or(CacheError::EncodingOverflow)?;
                    remaining = remaining.saturating_sub(batch);
                }
                if remaining > 0_usize {
                    let Ok(rem_u32) = u32::try_from(remaining) else {
                        return Err(CacheError::LimitExceeded);
                    };
                    let next_state = ReplayReaderState::Streaming {
                        file,
                        source_len,
                        domain,
                        acceptance,
                        hit_offset: DiskOffset(cur_offset),
                        remaining_hits: RecordCount(rem_u32),
                        diags_offset,
                        diag_count,
                    };
                    return Ok(ReplayAdvance::More {
                        step: CacheReplayStep::Chunk(chunk_hits),
                        next: next_state,
                    });
                }
                let diagnostics =
                    Self::read_all_diags(&file, diags_offset, diag_count, source_len)?;
                Ok(ReplayAdvance::Done(CacheReplayStep::Complete {
                    acceptance,
                    tail_hits: chunk_hits,
                    diagnostics,
                }))
            }
        }
    }

    /// Open or initialize a packed warm-cache batch session without instrumentation boilerplate.
    fn open_batch_inner(&self, request: CacheOpenRequest) -> Result<CacheBatchOpened, CacheError> {
        let (loaded, target, active) = match &self.settings.storage {
            CacheStorage::Disabled => (
                LazyIndexLoad {
                    index: BTreeMap::new(),
                    backing: DiskBacking::Absent,
                    status: CacheOpenStatus::Disabled,
                },
                CacheFileTarget::Disabled,
                Flag::Lowered,
            ),
            CacheStorage::Directory(dir) => {
                let file = writer::cache_file_path(dir, request.fingerprint);
                let lazy = writer::load_index_from_file(
                    &file,
                    request.fingerprint,
                    request.domain,
                    self.settings.limits,
                )?;
                (
                    lazy,
                    CacheFileTarget::File {
                        dir: dir.clone(),
                        file,
                    },
                    Flag::Raised,
                )
            }
        };
        let status = loaded.status;
        let token = BatchToken(self.next_seq().0);
        let meta = Arc::new(DiskBatchMeta {
            disk_index: loaded.index,
            disk_file: loaded.backing,
            target,
            fingerprint: request.fingerprint,
            domain: request.domain,
            limits: self.settings.limits,
        });
        let mut batches = self
            .sessions
            .batches
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if batches.len() >= ACTIVE_CACHE_SESSIONS {
            return Err(CacheError::LimitExceeded);
        }
        let mut pending = self
            .sessions
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if batches.contains_key(&token) || pending.contains_key(&token) {
            return Err(CacheError::DuplicateKey);
        }
        drop(batches.insert(token, meta));
        drop(pending.insert(
            token,
            PendingStageState {
                entries: Vec::new(),
                hits_in_ram: SpilledRecordCount(0_usize),
                spill: SpillSlot::Inactive,
            },
        ));
        drop(pending);
        drop(batches);
        Ok(CacheBatchOpened {
            token,
            status,
            active,
        })
    }
}

impl<I: Instruments + Send + Sync> CacheOutboundPort for CacheDiskAdapter<I> {
    fn open_batch(&self, request: CacheOpenRequest) -> Result<CacheBatchOpened, CacheError> {
        let start = self
            .instruments
            .enter(PointName::from(CacheDiskPoint::OpenBatch));
        let verdict = self.open_batch_inner(request);
        self.instruments.leave(start, &[]);
        verdict
    }

    fn probe(&self, batch: BatchToken, key: &CacheKey) -> Result<CacheProbe, CacheError> {
        let meta = self.lookup_batch(batch)?;
        Ok(match meta.disk_index.get(key) {
            Some(&entry_ref) => CacheProbe::Hit {
                estimated_decode_bytes: Self::estimate_entry_bytes(entry_ref),
            },
            None => CacheProbe::Miss,
        })
    }

    fn open_replay(&self, batch: BatchToken, key: &CacheKey) -> Result<ReplayToken, CacheError> {
        let batches = self
            .sessions
            .batches
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(meta) = batches.get(&batch) else {
            return Err(CacheError::ReadIo);
        };
        let Some(&entry_ref) = meta.disk_index.get(key) else {
            return Err(CacheError::ReadIo);
        };
        let acceptance = if entry_ref.tag.0 == TAG_ACCEPTED {
            SyntaxAcceptance::Accepted
        } else if entry_ref.tag.0 == TAG_REJECTED {
            SyntaxAcceptance::Rejected
        } else {
            return Err(CacheError::Corrupt);
        };
        let state = if entry_ref.hit_count.0 == 0_u32 && entry_ref.diag_count.0 == 0_u32 {
            ReplayReaderState::Ready {
                acceptance,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            }
        } else {
            let Ok(hit_count) = usize::try_from(entry_ref.hit_count.0) else {
                return Err(CacheError::LimitExceeded);
            };
            let Ok(diag_count) = usize::try_from(entry_ref.diag_count.0) else {
                return Err(CacheError::LimitExceeded);
            };
            if hit_count > meta.limits.hits_per_file.0 || diag_count > meta.limits.hits_per_file.0 {
                return Err(CacheError::LimitExceeded);
            }
            match &meta.disk_file {
                DiskBacking::Open(file) => ReplayReaderState::Streaming {
                    file: Arc::clone(file),
                    source_len: key.source_len,
                    domain: meta.domain,
                    acceptance,
                    hit_offset: entry_ref.hits_offset,
                    remaining_hits: entry_ref.hit_count,
                    diags_offset: entry_ref.diags_offset,
                    diag_count: entry_ref.diag_count,
                },
                DiskBacking::Absent => return Err(CacheError::ReadIo),
            }
        };
        let token = ReplayToken(self.next_seq().0);
        let mut replays = self
            .sessions
            .replays
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if replays.len() >= ACTIVE_CACHE_SESSIONS {
            return Err(CacheError::LimitExceeded);
        }
        if replays
            .insert(
                token,
                OwnedReplaySession {
                    owner: batch,
                    state,
                },
            )
            .is_some()
        {
            return Err(CacheError::DuplicateKey);
        }
        drop(replays);
        drop(batches);
        Ok(token)
    }

    fn next_replay_step(
        &self,
        batch: BatchToken,
        replay: ReplayToken,
    ) -> Result<CacheReplayStep, CacheError> {
        let owned = {
            let batches = self
                .sessions
                .batches
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(meta) = batches.get(&batch) else {
                return Err(CacheError::ReadIo);
            };
            if meta.limits.entries.0 == 0_usize {
                return Err(CacheError::LimitExceeded);
            }
            let mut replays = self
                .sessions
                .replays
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(entry) = replays.get(&replay) else {
                return Err(CacheError::ReadIo);
            };
            if entry.owner != batch {
                return Err(CacheError::ReadIo);
            }
            let Some(removed) = replays.remove(&replay) else {
                return Err(CacheError::ReadIo);
            };
            drop(replays);
            drop(batches);
            removed
        };
        match Self::advance_replay(owned.state)? {
            ReplayAdvance::More { step, next } => {
                let batches = self
                    .sessions
                    .batches
                    .read()
                    .unwrap_or_else(PoisonError::into_inner);
                if !batches.contains_key(&batch) {
                    return Err(CacheError::ReadIo);
                }
                let mut replays = self
                    .sessions
                    .replays
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if replays
                    .insert(
                        replay,
                        OwnedReplaySession {
                            owner: batch,
                            state: next,
                        },
                    )
                    .is_some()
                {
                    return Err(CacheError::DuplicateKey);
                }
                drop(replays);
                drop(batches);
                Ok(step)
            }
            ReplayAdvance::Done(step) => Ok(step),
        }
    }

    fn begin_hit_spill(
        &self,
        batch: BatchToken,
        source_len: CacheByteCount,
    ) -> Result<SpillToken, CacheError> {
        let meta = self.lookup_batch(batch)?;
        let CacheFileTarget::File { dir, .. } = &meta.target else {
            return Err(CacheError::WriteIo);
        };
        let spill = connection::open_streamed_spill(dir, self.next_seq(), source_len)?;
        let token = SpillToken(self.next_seq().0);
        let batches = self
            .sessions
            .batches
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        if !batches.contains_key(&batch) {
            return Err(CacheError::WriteIo);
        }
        let mut spills = self
            .sessions
            .spills
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if spills.len() >= ACTIVE_CACHE_SESSIONS {
            return Err(CacheError::LimitExceeded);
        }
        if spills
            .insert(
                token,
                OwnedSpillSession {
                    owner: batch,
                    spill,
                },
            )
            .is_some()
        {
            return Err(CacheError::DuplicateKey);
        }
        drop(spills);
        drop(batches);
        Ok(token)
    }

    fn append_spill_hits(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        hits: &[DirectHit],
    ) -> Result<(), CacheError> {
        let meta = self.lookup_batch(batch)?;
        let mut spills = self
            .sessions
            .spills
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(active) = spills.get_mut(&spill) else {
            return Err(CacheError::WriteIo);
        };
        if active.owner != batch {
            return Err(CacheError::WriteIo);
        }
        active.spill.append_hits(hits, meta.domain, meta.limits)
    }

    fn commit_hit_spill(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        commit: StreamSpillCommit,
    ) -> Result<(), CacheError> {
        let meta = self.lookup_batch(batch)?;
        let mut active_spill = {
            let mut spills = self
                .sessions
                .spills
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(entry) = spills.get(&spill) else {
                return Err(CacheError::WriteIo);
            };
            if entry.owner != batch {
                return Err(CacheError::WriteIo);
            }
            let Some(removed) = spills.remove(&spill) else {
                return Err(CacheError::WriteIo);
            };
            removed.spill
        };
        if commit.key.path.0.len() > meta.limits.path_bytes.0
            || commit.key.module.0.len() > meta.limits.path_bytes.0
        {
            return Err(CacheError::LimitExceeded);
        }
        if commit.diagnostics.len() > meta.limits.hits_per_file.0 {
            return Err(CacheError::LimitExceeded);
        }
        for diag in &commit.diagnostics {
            schemas::validate_span(diag.start, diag.end, commit.key.source_len)?;
        }
        let tag = match commit.acceptance {
            SyntaxAcceptance::Accepted => OutcomeTag(TAG_ACCEPTED),
            SyntaxAcceptance::Rejected => OutcomeTag(TAG_REJECTED),
            SyntaxAcceptance::Undetermined => return Err(CacheError::Corrupt),
        };
        let CacheFileTarget::File { dir, .. } = &meta.target else {
            return Ok(());
        };
        let mut pending = self
            .sessions
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(stage) = pending.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        if matches!(stage.spill, SpillSlot::Inactive) {
            let pending_spill = connection::open_pending_spill(dir, self.next_seq())?;
            stage.spill = SpillSlot::Active(pending_spill);
        }
        if let SpillSlot::Active(pending_spill) = &mut stage.spill {
            let spilled =
                pending_spill.append_streamed(tag, &mut active_spill, &commit.diagnostics)?;
            stage.entries.push(StagedEntry {
                key: commit.key,
                outcome: PendingOutcome::Spilled(spilled),
            });
            return Ok(());
        }
        Err(CacheError::WriteIo)
    }

    fn discard_hit_spill(&self, batch: BatchToken, spill: SpillToken) {
        let mut spills = self
            .sessions
            .spills
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let owned = spills.get(&spill).is_some_and(|entry| entry.owner == batch);
        if owned {
            drop(spills.remove(&spill));
        }
    }

    fn record_outcome(
        &self,
        batch: BatchToken,
        key: CacheKey,
        outcome: &CachedOutcome,
    ) -> Result<(), CacheError> {
        let meta = self.lookup_batch(batch)?;
        let CacheFileTarget::File { dir, .. } = &meta.target else {
            return Ok(());
        };
        if key.path.0.len() > meta.limits.path_bytes.0
            || key.module.0.len() > meta.limits.path_bytes.0
        {
            return Err(CacheError::LimitExceeded);
        }
        schemas::validate_outcome(outcome, meta.domain, key.source_len, meta.limits)?;
        let counts = schemas::outcome_counts(outcome);
        let mut pending = self
            .sessions
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(stage) = pending.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        let next_in_ram = stage.hits_in_ram.0.saturating_add(counts.hits.0);
        if next_in_ram > PENDING_SPILL_THRESHOLD {
            if matches!(stage.spill, SpillSlot::Inactive) {
                let pending_spill = connection::open_pending_spill(dir, self.next_seq())?;
                stage.spill = SpillSlot::Active(pending_spill);
            }
            if let SpillSlot::Active(spill) = &mut stage.spill {
                let spilled = spill.append_outcome(outcome)?;
                stage.entries.push(StagedEntry {
                    key,
                    outcome: PendingOutcome::Spilled(spilled),
                });
                return Ok(());
            }
        }
        stage.hits_in_ram = SpilledRecordCount(next_in_ram);
        stage.entries.push(StagedEntry {
            key,
            outcome: PendingOutcome::InMemory(outcome.clone()),
        });
        Ok(())
    }

    fn flush_batch(&self, batch: BatchToken) -> Result<(), CacheError> {
        let (meta, stage) = {
            let mut batches = self
                .sessions
                .batches
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let Some(meta) = batches.remove(&batch) else {
                return Ok(());
            };
            self.sessions
                .replays
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|_, entry| entry.owner != batch);
            self.sessions
                .spills
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|_, entry| entry.owner != batch);
            let stage = self
                .sessions
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&batch);
            drop(batches);
            let Some(stage) = stage else {
                return Ok(());
            };
            (meta, stage)
        };
        let CacheFileTarget::File { dir, file } = &meta.target else {
            return Ok(());
        };
        if stage.entries.is_empty() {
            return Ok(());
        }
        let dir_owned = dir.clone();
        let file_owned = file.clone();
        let fingerprint = meta.fingerprint;
        let domain = meta.domain;
        let limits = meta.limits;
        drop(meta);

        let mut pending_map: BTreeMap<CacheKey, PendingOutcome> = BTreeMap::new();
        for staged in stage.entries {
            if pending_map.insert(staged.key, staged.outcome).is_some() {
                // Newer staged entry for the same key supersedes an earlier one.
            }
        }
        let excess = pending_map.len().saturating_sub(limits.entries.0);
        let mut remaining_evict = excess;
        while remaining_evict > 0_usize && pending_map.pop_first().is_some() {
            remaining_evict = remaining_evict.saturating_sub(1_usize);
        }
        if remaining_evict > 0_usize {
            return Err(CacheError::LimitExceeded);
        }
        let spill_ref = match &stage.spill {
            SpillSlot::Inactive => SpillFileRef::Absent,
            SpillSlot::Active(spill_file) => SpillFileRef::Active(spill_file.reader_file()),
        };
        let seq = self.next_seq();
        writer::flush_streaming_merge(
            AtomicMergeRequest {
                dir: &dir_owned,
                file: &file_owned,
                seq,
                fingerprint,
                domain,
                limits,
            },
            pending_map,
            spill_ref,
        )?;
        drop(stage.spill);
        Ok(())
    }

    fn discard_batch(&self, batch: BatchToken) {
        let (removed_meta, removed_stage) = {
            let mut batches = self
                .sessions
                .batches
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let removed_meta = batches.remove(&batch);
            self.sessions
                .replays
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|_, entry| entry.owner != batch);
            self.sessions
                .spills
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|_, entry| entry.owner != batch);
            let removed_stage = self
                .sessions
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&batch);
            drop(batches);
            (removed_meta, removed_stage)
        };
        drop(removed_stage);
        drop(removed_meta);
    }
}
