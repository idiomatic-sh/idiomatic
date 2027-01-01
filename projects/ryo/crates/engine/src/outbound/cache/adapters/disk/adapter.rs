//! Packed disk adapter implementing `CacheOutboundPort` with lazy `pread` and atomic merge-flush.

use super::connection::{
    self, CacheFileTarget, DiskBacking, DiskBatchMeta, OwnedReplaySession, OwnedSpillSession,
    PendingStageState, ReplayAdvance, ReplayReaderState, ReplaySlot, SpillSessionSlot, SpillSlot,
};
use super::constants::{
    ACTIVE_CACHE_SESSIONS, PENDING_SPILL_THRESHOLD, TAG_ACCEPTED, TAG_REJECTED,
};
use super::schemas;
use super::settings::CacheDiskSettings;
use super::types::{
    ActiveCacheSessions, CacheDiskPoint, DiskEntryRef, OutcomeTag, PendingOutcome,
    ResolvedDiskPath, SessionRegistry, SpillFileRef, SpilledRecordCount, StagedEntry, TempFileSeq,
};
use super::writer::{self, AtomicMergeRequest, LazyIndexLoad};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BatchToken, CacheBatchOpened, CacheByteCount, CacheEntryPath, CacheKey, CacheOpenRequest,
    CacheOpenStatus, CacheProbe, CacheReplayStep, CacheSourceBytes, CacheStorage, CachedOutcome,
    DiskSourceFile, ReplayToken, SpillToken, StreamSpillCommit,
};
use instrumentation::{Instruments, PointName};
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs::{self, File};
use std::io::{ErrorKind, Read as _};
use std::mem;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Result of detaching an open batch session and sweeping its owned cursors and spills.
enum DetachedBatch {
    /// Batch token was already closed or unknown.
    Absent,
    /// Detached open batch metadata, pending staging buffer, and atomic merge sequence number.
    Removed {
        /// Detached batch metadata.
        meta: Arc<DiskBatchMeta>,
        /// Detached pending staging buffer.
        stage: PendingStageState,
        /// Unique sequence identifier for temporary flush output files.
        seq: TempFileSeq,
    },
}

/// Concrete single-lock session registry instantiated by [`CacheDiskAdapter`].
type DiskSessionRegistry =
    SessionRegistry<Arc<DiskBatchMeta>, PendingStageState, ReplaySlot, SpillSessionSlot>;

/// Packed disk warm-cache adapter owning its configured storage directory and bounded sessions.
#[derive(Clone, Debug)]
pub(super) struct CacheDiskAdapter<I> {
    /// Backing storage mode and retention limits bound at construction.
    settings: Arc<CacheDiskSettings>,
    /// Single-lock bounded concurrent session registry capped by `ACTIVE_CACHE_SESSIONS`.
    pub(super) sessions: Arc<
        ActiveCacheSessions<Arc<DiskBatchMeta>, PendingStageState, ReplaySlot, SpillSessionSlot>,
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
                registry: Mutex::new(SessionRegistry {
                    batches: BTreeMap::new(),
                    pending: BTreeMap::new(),
                    replays: BTreeMap::new(),
                    spills: BTreeMap::new(),
                    next_seq: TempFileSeq(1_u64),
                }),
            }),
            instruments,
        }
    }

    /// Acquire the single session registry lock, recovering from any poisoned holder.
    fn lock_sessions(&self) -> MutexGuard<'_, DiskSessionRegistry> {
        self.sessions
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Allocate the next unique sequence identifier while holding the registry lock.
    const fn next_seq(reg: &mut DiskSessionRegistry) -> TempFileSeq {
        let current = reg.next_seq;
        reg.next_seq = TempFileSeq(current.0.wrapping_add(1_u64));
        current
    }

    /// Clone the open batch metadata handle for `batch`, if active.
    fn lookup_batch(&self, batch: BatchToken) -> Result<Arc<DiskBatchMeta>, CacheError> {
        self.lock_sessions()
            .batches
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

    /// Build a validated pull-based [`ReplayReaderState`] from `meta` and `entry_ref`.
    fn build_replay_state(
        meta: &DiskBatchMeta,
        key: &CacheKey,
        entry_ref: DiskEntryRef,
    ) -> Result<ReplayReaderState, CacheError> {
        let acceptance = if entry_ref.tag.0 == TAG_ACCEPTED {
            SyntaxAcceptance::Accepted
        } else if entry_ref.tag.0 == TAG_REJECTED {
            SyntaxAcceptance::Rejected
        } else {
            return Err(CacheError::Corrupt);
        };
        if entry_ref.hit_count.0 == 0_u32 && entry_ref.diag_count.0 == 0_u32 {
            return Ok(ReplayReaderState::Ready {
                acceptance,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            });
        }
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
            DiskBacking::Open(file) => Ok(ReplayReaderState::Streaming {
                file: Arc::clone(file),
                source_len: key.source_len,
                domain: meta.domain,
                acceptance,
                hit_offset: entry_ref.hits_offset,
                remaining_hits: entry_ref.hit_count,
                diags_offset: entry_ref.diags_offset,
                diag_count: entry_ref.diag_count,
            }),
            DiskBacking::Absent => Err(CacheError::ReadIo),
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
                match fs::metadata(dir) {
                    Ok(meta) if !meta.is_dir() => return Err(CacheError::ReadIo),
                    Ok(_) => {}
                    Err(err) if err.kind() == ErrorKind::NotFound => {}
                    Err(_) => return Err(CacheError::ReadIo),
                }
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
        let meta = Arc::new(DiskBatchMeta {
            disk_index: loaded.index,
            disk_file: loaded.backing,
            target,
            fingerprint: request.fingerprint,
            domain: request.domain,
            limits: self.settings.limits,
        });
        let mut reg = self.lock_sessions();
        if reg.batches.len() >= ACTIVE_CACHE_SESSIONS {
            return Err(CacheError::LimitExceeded);
        }
        let token = BatchToken(Self::next_seq(&mut reg).0);
        if reg.batches.contains_key(&token) || reg.pending.contains_key(&token) {
            return Err(CacheError::DuplicateKey);
        }
        drop(reg.batches.insert(token, meta));
        drop(reg.pending.insert(
            token,
            PendingStageState {
                entries: Vec::new(),
                hits_in_ram: SpilledRecordCount(0_usize),
                spill: SpillSlot::Inactive,
            },
        ));
        drop(reg);
        Ok(CacheBatchOpened {
            token,
            status,
            active,
        })
    }

    /// Atomically detach `batch` and sweep all owned replay slots (active and in-flight) and spills.
    fn detach_batch(&self, batch: BatchToken) -> DetachedBatch {
        let mut reg = self.lock_sessions();
        let Some(meta) = reg.batches.remove(&batch) else {
            return DetachedBatch::Absent;
        };
        reg.replays.retain(|_, slot| slot.owner() != batch);
        reg.spills.retain(|_, slot| slot.owner() != batch);
        let stage = reg.pending.remove(&batch);
        let seq = Self::next_seq(&mut reg);
        drop(reg);
        match stage {
            Some(stage) => DetachedBatch::Removed { meta, stage, seq },
            None => {
                drop(meta);
                DetachedBatch::Absent
            }
        }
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
        let mut reg = self.lock_sessions();
        let state = {
            let Some(meta) = reg.batches.get(&batch) else {
                return Err(CacheError::ReadIo);
            };
            let Some(&entry_ref) = meta.disk_index.get(key) else {
                return Err(CacheError::ReadIo);
            };
            Self::build_replay_state(meta, key, entry_ref)?
        };
        if reg.replays.len() >= ACTIVE_CACHE_SESSIONS {
            return Err(CacheError::LimitExceeded);
        }
        let token = ReplayToken(Self::next_seq(&mut reg).0);
        if reg
            .replays
            .insert(
                token,
                ReplaySlot::Active(OwnedReplaySession {
                    owner: batch,
                    state,
                }),
            )
            .is_some()
        {
            return Err(CacheError::DuplicateKey);
        }
        drop(reg);
        Ok(token)
    }

    fn next_replay_step(
        &self,
        batch: BatchToken,
        replay: ReplayToken,
    ) -> Result<CacheReplayStep, CacheError> {
        let owned = {
            let mut reg = self.lock_sessions();
            let Some(meta) = reg.batches.get(&batch) else {
                return Err(CacheError::ReadIo);
            };
            if meta.limits.entries.0 == 0_usize {
                return Err(CacheError::LimitExceeded);
            }
            let Some(slot) = reg.replays.get_mut(&replay) else {
                return Err(CacheError::ReadIo);
            };
            match slot {
                ReplaySlot::Active(session) if session.owner == batch => {}
                ReplaySlot::Active(_) | ReplaySlot::InFlight { .. } => {
                    return Err(CacheError::ReadIo);
                }
            }
            let ReplaySlot::Active(session) =
                mem::replace(slot, ReplaySlot::InFlight { owner: batch })
            else {
                return Err(CacheError::ReadIo);
            };
            drop(reg);
            session
        };
        let advance = owned.state.advance();
        let mut reg = self.lock_sessions();
        let batch_open = reg.batches.contains_key(&batch);
        let verdict = match (advance, reg.replays.entry(replay)) {
            (Ok(ReplayAdvance::More { step, next }), Entry::Occupied(mut occ))
                if batch_open
                    && matches!(occ.get(), ReplaySlot::InFlight { owner } if *owner == batch) =>
            {
                *occ.get_mut() = ReplaySlot::Active(OwnedReplaySession {
                    owner: batch,
                    state: next,
                });
                Ok(step)
            }
            (Ok(ReplayAdvance::Done(step)), Entry::Occupied(occ))
                if batch_open
                    && matches!(occ.get(), ReplaySlot::InFlight { owner } if *owner == batch) =>
            {
                drop(occ.remove());
                Ok(step)
            }
            (Ok(ReplayAdvance::More { .. } | ReplayAdvance::Done(_)), Entry::Occupied(occ)) => {
                if matches!(occ.get(), ReplaySlot::InFlight { owner } if *owner == batch) {
                    drop(occ.remove());
                }
                Err(CacheError::ReadIo)
            }
            (Ok(ReplayAdvance::More { .. } | ReplayAdvance::Done(_)), Entry::Vacant(_)) => {
                Err(CacheError::ReadIo)
            }
            (Err(err), Entry::Occupied(occ)) => {
                if matches!(occ.get(), ReplaySlot::InFlight { owner } if *owner == batch) {
                    drop(occ.remove());
                }
                Err(err)
            }
            (Err(err), Entry::Vacant(_)) => Err(err),
        };
        drop(reg);
        verdict
    }

    fn begin_hit_spill(
        &self,
        batch: BatchToken,
        source_len: CacheByteCount,
    ) -> Result<SpillToken, CacheError> {
        let (meta, seq) = {
            let mut reg = self.lock_sessions();
            let Some(meta) = reg.batches.get(&batch).cloned() else {
                return Err(CacheError::ReadIo);
            };
            let seq = Self::next_seq(&mut reg);
            drop(reg);
            (meta, seq)
        };
        let CacheFileTarget::File { dir, .. } = &meta.target else {
            return Err(CacheError::WriteIo);
        };
        let spill = connection::open_streamed_spill(dir, seq, source_len)?;
        let mut reg = self.lock_sessions();
        if !reg.batches.contains_key(&batch) {
            return Err(CacheError::WriteIo);
        }
        if reg.spills.len() >= ACTIVE_CACHE_SESSIONS {
            return Err(CacheError::LimitExceeded);
        }
        let token = SpillToken(Self::next_seq(&mut reg).0);
        if reg
            .spills
            .insert(
                token,
                SpillSessionSlot::Active(OwnedSpillSession {
                    owner: batch,
                    spill,
                }),
            )
            .is_some()
        {
            return Err(CacheError::DuplicateKey);
        }
        drop(reg);
        Ok(token)
    }

    fn append_spill_hits(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        hits: &[DirectHit],
    ) -> Result<(), CacheError> {
        let (meta, mut owned) = {
            let mut reg = self.lock_sessions();
            let Some(meta) = reg.batches.get(&batch).cloned() else {
                return Err(CacheError::ReadIo);
            };
            let Some(slot) = reg.spills.get_mut(&spill) else {
                return Err(CacheError::WriteIo);
            };
            match slot {
                SpillSessionSlot::Active(session) if session.owner == batch => {}
                SpillSessionSlot::Active(_) | SpillSessionSlot::InFlight { .. } => {
                    return Err(CacheError::WriteIo);
                }
            }
            let SpillSessionSlot::Active(session) =
                mem::replace(slot, SpillSessionSlot::InFlight { owner: batch })
            else {
                return Err(CacheError::WriteIo);
            };
            drop(reg);
            (meta, session)
        };
        let verdict = owned.spill.append_hits(hits, meta.domain, meta.limits);
        let mut reg = self.lock_sessions();
        let batch_open = reg.batches.contains_key(&batch);
        let outcome = match reg.spills.entry(spill) {
            Entry::Occupied(mut occ)
                if batch_open
                    && matches!(occ.get(), SpillSessionSlot::InFlight { owner } if *owner == batch) =>
            {
                *occ.get_mut() = SpillSessionSlot::Active(owned);
                verdict
            }
            Entry::Occupied(occ) => {
                if matches!(occ.get(), SpillSessionSlot::InFlight { owner } if *owner == batch) {
                    drop(occ.remove());
                }
                Err(CacheError::WriteIo)
            }
            Entry::Vacant(_) => Err(CacheError::WriteIo),
        };
        drop(reg);
        outcome
    }

    fn commit_hit_spill(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        commit: StreamSpillCommit,
    ) -> Result<(), CacheError> {
        let (meta, mut active_spill) = {
            let mut reg = self.lock_sessions();
            let Some(meta) = reg.batches.get(&batch).cloned() else {
                return Err(CacheError::ReadIo);
            };
            let is_owned_active = matches!(
                reg.spills.get(&spill),
                Some(SpillSessionSlot::Active(entry)) if entry.owner == batch
            );
            if !is_owned_active {
                return Err(CacheError::WriteIo);
            }
            let Some(SpillSessionSlot::Active(removed)) = reg.spills.remove(&spill) else {
                return Err(CacheError::WriteIo);
            };
            drop(reg);
            (meta, removed.spill)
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
        let mut reg = self.lock_sessions();
        if !reg.batches.contains_key(&batch) {
            return Err(CacheError::WriteIo);
        }
        let seq = Self::next_seq(&mut reg);
        let Some(stage) = reg.pending.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        if matches!(stage.spill, SpillSlot::Inactive) {
            let pending_spill = connection::open_pending_spill(dir, seq)?;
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
        let mut reg = self.lock_sessions();
        let owned = reg
            .spills
            .get(&spill)
            .is_some_and(|slot| slot.owner() == batch);
        if owned {
            drop(reg.spills.remove(&spill));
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
        let mut reg = self.lock_sessions();
        if !reg.batches.contains_key(&batch) {
            return Err(CacheError::WriteIo);
        }
        let seq = Self::next_seq(&mut reg);
        let Some(stage) = reg.pending.get_mut(&batch) else {
            return Err(CacheError::WriteIo);
        };
        let next_in_ram = stage.hits_in_ram.0.saturating_add(counts.hits.0);
        if next_in_ram > PENDING_SPILL_THRESHOLD {
            if matches!(stage.spill, SpillSlot::Inactive) {
                let pending_spill = connection::open_pending_spill(dir, seq)?;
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
        let DetachedBatch::Removed { meta, stage, seq } = self.detach_batch(batch) else {
            return Ok(());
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
        drop(self.detach_batch(batch));
    }

    fn read_disk_source(
        &self,
        root: &Path,
        relative: &CacheEntryPath,
    ) -> Result<DiskSourceFile, CacheError> {
        let full_path = match connection::resolve_contained_path(root, relative)? {
            ResolvedDiskPath::Present(path) => path,
            ResolvedDiskPath::Missing => {
                return Ok(DiskSourceFile {
                    bytes: CacheSourceBytes(Vec::new()),
                    executable: Flag::Lowered,
                    readable: Flag::Lowered,
                });
            }
        };
        let meta = fs::metadata(&full_path).map_err(|_| CacheError::ReadIo)?;
        if !meta.is_file() {
            return Err(CacheError::ReadIo);
        }
        let cap = u64::try_from(self.settings.limits.file_bytes.0)
            .map_err(|_| CacheError::LimitExceeded)?;
        if meta.len() > cap {
            return Err(CacheError::LimitExceeded);
        }
        #[cfg(unix)]
        let executable = if meta.permissions().mode() & 0o111_u32 != 0_u32 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        #[cfg(not(unix))]
        let executable = Flag::Lowered;
        let file = match File::open(&full_path) {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                return Ok(DiskSourceFile {
                    bytes: CacheSourceBytes(Vec::new()),
                    executable,
                    readable: Flag::Lowered,
                });
            }
            Err(_) => return Err(CacheError::ReadIo),
        };
        let capacity = usize::try_from(meta.len()).map_err(|_| CacheError::LimitExceeded)?;
        let mut bytes = Vec::with_capacity(capacity);
        let read_limit = cap.saturating_add(1_u64);
        let read_len = match file.take(read_limit).read_to_end(&mut bytes) {
            Ok(len) => len,
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                return Ok(DiskSourceFile {
                    bytes: CacheSourceBytes(Vec::new()),
                    executable,
                    readable: Flag::Lowered,
                });
            }
            Err(_) => return Err(CacheError::ReadIo),
        };
        if read_len > self.settings.limits.file_bytes.0 {
            return Err(CacheError::LimitExceeded);
        }
        Ok(DiskSourceFile {
            bytes: CacheSourceBytes(bytes),
            executable,
            readable: Flag::Raised,
        })
    }

    fn stat_disk_bytes(&self, root: &Path, relative: &CacheEntryPath) -> CacheByteCount {
        let Ok(ResolvedDiskPath::Present(full_path)) =
            connection::resolve_contained_path(root, relative)
        else {
            return CacheByteCount(0_u64);
        };
        match fs::metadata(&full_path) {
            Ok(meta) if meta.is_file() => CacheByteCount(meta.len()),
            Ok(_) | Err(_) => CacheByteCount(0_u64),
        }
    }
}
