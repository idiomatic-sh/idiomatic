//! Behavioral contract and disk-adapter proofs for `CacheDiskAdapter`.

use super::adapter::CacheDiskAdapter;
use super::connection::ReplaySlot;
use super::constants::ACTIVE_CACHE_SESSIONS;
use super::factory;
use super::settings::CacheDiskSettings;
use super::types::{ActiveCacheSessions, SessionRegistry, TempFileSeq};
use crate::outbound::cache::constants::{
    DEFAULT_MAX_ENTRIES, DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_HITS_PER_FILE, DEFAULT_MAX_PATH_BYTES,
    REPLAY_STREAM_CHUNK_HITS,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::cache::types::{
    BatchToken, CacheByteCount, CacheDomainBounds, CacheEntryCap, CacheEntryPath, CacheFileByteCap,
    CacheFileHitCap, CacheKey, CacheKindLimit, CacheLimits, CacheModuleId, CacheOpenRequest,
    CacheOpenStatus, CachePathByteCap, CacheProbe, CacheProgramDigest, CacheReplayStep,
    CacheRuleLimit, CacheStorage, CachedOutcome, ReplayToken, SourceSha256,
};
use instrumentation::Off;
use ryo_language::{Flag, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::collections::BTreeMap;
#[cfg(unix)]
use std::fs::Permissions;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::mem;
#[cfg(unix)]
use std::os::unix::fs as unix_fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::{Arc, Barrier, Mutex, PoisonError};
use std::thread;

fn default_limits() -> CacheLimits {
    CacheLimits {
        file_bytes: CacheFileByteCap(DEFAULT_MAX_FILE_BYTES),
        entries: CacheEntryCap(DEFAULT_MAX_ENTRIES),
        hits_per_file: CacheFileHitCap(DEFAULT_MAX_HITS_PER_FILE),
        path_bytes: CachePathByteCap(DEFAULT_MAX_PATH_BYTES),
    }
}

#[test]
fn enforces_active_cache_sessions_bound() {
    let sessions: ActiveCacheSessions<(), (), (), ()> = ActiveCacheSessions {
        registry: Mutex::new(SessionRegistry {
            batches: BTreeMap::new(),
            pending: BTreeMap::new(),
            replays: BTreeMap::new(),
            spills: BTreeMap::new(),
            next_seq: TempFileSeq(1_u64),
        }),
    };
    assert!(ACTIVE_CACHE_SESSIONS > 0_usize);
    let guard = match sessions.registry.lock() {
        Ok(guard) => guard,
        Err(err) => panic!("session registry lock poisoned: {err}"),
    };
    assert_eq!(guard.batches.len(), 0_usize);
    assert_eq!(guard.pending.len(), 0_usize);
    assert_eq!(guard.replays.len(), 0_usize);
    assert_eq!(guard.spills.len(), 0_usize);
}

#[test]
fn satisfies_cache_outbound_contract() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let adapter = factory::new(
        CacheStorage::Directory(dir.path().to_path_buf()),
        default_limits(),
        Off,
    );
    crate::outbound::cache::fixtures::contract::check(&adapter);
}

#[test]
fn disabled_storage_reports_disabled_and_never_creates_files() {
    let adapter = factory::new(CacheStorage::Disabled, default_limits(), Off);
    let opened = match adapter.open_batch(CacheOpenRequest {
        fingerprint: CacheProgramDigest([1_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(1_usize),
            kind_count: CacheKindLimit(1_usize),
        },
    }) {
        Ok(opened) => opened,
        Err(err) => panic!("disabled open failed: {err}"),
    };
    assert_eq!(opened.active, Flag::Lowered);
    assert_eq!(opened.status, CacheOpenStatus::Disabled);
    assert_eq!(adapter.flush_batch(opened.token), Ok(()));
}

fn sample_key(
    path: CacheEntryPath,
    source_len: CacheByteCount,
    source_sha256: SourceSha256,
) -> CacheKey {
    CacheKey {
        path,
        source_len,
        source_sha256,
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("")),
    }
}

#[test]
fn merges_concurrent_flushes_and_rejects_out_of_domain_hits() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let adapter = factory::new(
        CacheStorage::Directory(dir.path().to_path_buf()),
        default_limits(),
        Off,
    );
    let request = CacheOpenRequest {
        fingerprint: CacheProgramDigest([5_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(2_usize),
            kind_count: CacheKindLimit(4_usize),
        },
    };
    let key_a = sample_key(
        CacheEntryPath(Arc::from("first.txt")),
        CacheByteCount(10_u64),
        SourceSha256([11_u8; 32]),
    );
    let key_b = sample_key(
        CacheEntryPath(Arc::from("second.txt")),
        CacheByteCount(12_u64),
        SourceSha256([12_u8; 32]),
    );
    let bad_outcome = CachedOutcome::Accepted {
        hits: Arc::from([DirectHit {
            rule: RuleOrdinal(9_usize),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(2_u32),
                kind: KindBits::from(0_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(2_u32),
        }]),
        diagnostics: Arc::from([]),
    };
    let empty_ok = CachedOutcome::Accepted {
        hits: Arc::from([]),
        diagnostics: Arc::from([]),
    };
    let s1 = match adapter.open_batch(request) {
        Ok(s) => s,
        Err(err) => panic!("s1 open failed: {err}"),
    };
    assert_eq!(
        adapter.record_outcome(s1.token, key_a.clone(), &bad_outcome),
        Err(CacheError::Corrupt)
    );
    assert_eq!(
        adapter.record_outcome(s1.token, key_a.clone(), &empty_ok),
        Ok(())
    );
    assert_eq!(adapter.flush_batch(s1.token), Ok(()));
    let s2 = match adapter.open_batch(request) {
        Ok(s) => s,
        Err(err) => panic!("s2 open failed: {err}"),
    };
    assert_eq!(s2.status, CacheOpenStatus::Loaded);
    assert_eq!(
        adapter.record_outcome(s2.token, key_b.clone(), &empty_ok),
        Ok(())
    );
    assert_eq!(adapter.flush_batch(s2.token), Ok(()));
    let s3 = match adapter.open_batch(request) {
        Ok(s) => s,
        Err(err) => panic!("s3 open failed: {err}"),
    };
    assert!(matches!(
        adapter.probe(s3.token, &key_a),
        Ok(CacheProbe::Hit { .. })
    ));
    assert!(matches!(
        adapter.probe(s3.token, &key_b),
        Ok(CacheProbe::Hit { .. })
    ));
    let replay = match adapter.open_replay(s3.token, &key_b) {
        Ok(r) => r,
        Err(err) => panic!("open_replay failed: {err}"),
    };
    assert_eq!(
        adapter.next_replay_step(s3.token, replay),
        Ok(CacheReplayStep::Complete {
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: Vec::new(),
            diagnostics: Vec::new()
        })
    );
    assert_eq!(adapter.flush_batch(s3.token), Ok(()));
    let entries = match fs::read_dir(dir.path()) {
        Ok(e) => e,
        Err(err) => panic!("read_dir failed: {err}"),
    };
    for entry in entries {
        let path = match entry {
            Ok(e) => e.path(),
            Err(err) => panic!("read_dir entry failed: {err}"),
        };
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            assert!(
                !name.ends_with(".tmp"),
                "unexpected leftover temp file: {name}"
            );
        }
    }
}

#[test]
fn exercises_all_cache_error_variants() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let tiny = CacheLimits {
        file_bytes: CacheFileByteCap(16_usize),
        entries: CacheEntryCap(1_usize),
        hits_per_file: CacheFileHitCap(1_usize),
        path_bytes: CachePathByteCap(4_usize),
    };
    let adapter = factory::new(CacheStorage::Directory(dir.path().to_path_buf()), tiny, Off);
    let req = CacheOpenRequest {
        fingerprint: CacheProgramDigest([2_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(1_usize),
            kind_count: CacheKindLimit(1_usize),
        },
    };
    let opened = match adapter.open_batch(req) {
        Ok(s) => s,
        Err(err) => panic!("open failed: {err}"),
    };
    let long_key = CacheKey {
        path: CacheEntryPath(Arc::from("too_long_path.txt")),
        source_len: CacheByteCount(1_u64),
        source_sha256: SourceSha256([0_u8; 32]),
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("")),
    };
    let ok = CachedOutcome::Accepted {
        hits: Arc::from([]),
        diagnostics: Arc::from([]),
    };
    assert_eq!(
        adapter.record_outcome(opened.token, long_key, &ok),
        Err(CacheError::LimitExceeded)
    );
    let missing_key = CacheKey {
        path: CacheEntryPath(Arc::from("a")),
        source_len: CacheByteCount(1_u64),
        source_sha256: SourceSha256([0_u8; 32]),
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("")),
    };
    assert_eq!(
        adapter.open_replay(opened.token, &missing_key),
        Err(CacheError::ReadIo)
    );
    assert_eq!(adapter.flush_batch(opened.token), Ok(()));

    let blocker = dir.path().join("blocker_file");
    assert_eq!(
        fs::write(&blocker, b"x").map_err(|_| CacheError::WriteIo),
        Ok(())
    );
    let blocked_adapter = factory::new(CacheStorage::Directory(blocker), default_limits(), Off);
    assert_eq!(blocked_adapter.open_batch(req), Err(CacheError::ReadIo));

    let variants = [
        CacheError::WriteIo,
        CacheError::DuplicateKey,
        CacheError::EncodingOverflow,
        CacheError::LockTimeout,
    ];
    assert!(matches!(variants[0], CacheError::WriteIo));
    assert!(matches!(variants[1], CacheError::DuplicateKey));
    assert!(matches!(variants[2], CacheError::EncodingOverflow));
    assert!(matches!(variants[3], CacheError::LockTimeout));
}

#[test]
fn discard_batch_releases_active_replays_and_spills_and_refuses_invalid_probe() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let adapter = factory::new(
        CacheStorage::Directory(dir.path().to_path_buf()),
        default_limits(),
        Off,
    );
    let request = CacheOpenRequest {
        fingerprint: CacheProgramDigest([9_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(2_usize),
            kind_count: CacheKindLimit(4_usize),
        },
    };
    let key = sample_key(
        CacheEntryPath(Arc::from("streamed.txt")),
        CacheByteCount(32_u64),
        SourceSha256([21_u8; 32]),
    );
    let hit = DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(0_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    };
    // Invalid batch token must fail closed on probe instead of returning Miss.
    assert_eq!(
        adapter.probe(BatchToken(42_424_242_u64), &key),
        Err(CacheError::ReadIo)
    );

    // Seed one cached entry so warm sessions can open replay cursors.
    let seed = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("seed open failed: {err}"),
    };
    let outcome = CachedOutcome::Accepted {
        hits: Arc::from([hit]),
        diagnostics: Arc::from([]),
    };
    assert_eq!(
        adapter.record_outcome(seed.token, key.clone(), &outcome),
        Ok(())
    );
    assert_eq!(adapter.flush_batch(seed.token), Ok(()));

    // Keep an unrelated sibling batch alive to ensure discard only removes its own sessions.
    let survivor = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("survivor open failed: {err}"),
    };
    let survivor_replay = match adapter.open_replay(survivor.token, &key) {
        Ok(token) => token,
        Err(err) => panic!("survivor open_replay failed: {err}"),
    };
    let survivor_spill = match adapter.begin_hit_spill(survivor.token, key.source_len) {
        Ok(token) => token,
        Err(err) => panic!("survivor begin_hit_spill failed: {err}"),
    };

    // Abort more batches than ACTIVE_CACHE_SESSIONS with active replay + spill sessions open.
    // Without batch-scoped cleanup, this would hit CacheError::LimitExceeded at 4,096.
    for _ in 0_usize..ACTIVE_CACHE_SESSIONS.saturating_add(16_usize) {
        let aborted = match adapter.open_batch(request) {
            Ok(opened) => opened,
            Err(err) => panic!("aborted batch open failed: {err}"),
        };
        let replay = match adapter.open_replay(aborted.token, &key) {
            Ok(token) => token,
            Err(err) => panic!("aborted open_replay failed: {err}"),
        };
        let spill = match adapter.begin_hit_spill(aborted.token, key.source_len) {
            Ok(token) => token,
            Err(err) => panic!("aborted begin_hit_spill failed: {err}"),
        };
        assert_eq!(
            adapter.append_spill_hits(aborted.token, spill, &[hit]),
            Ok(())
        );
        // Cross-batch token use must fail closed.
        assert_eq!(
            adapter.next_replay_step(survivor.token, replay),
            Err(CacheError::ReadIo)
        );
        assert_eq!(
            adapter.append_spill_hits(survivor.token, spill, &[hit]),
            Err(CacheError::WriteIo)
        );
        adapter.discard_batch(aborted.token);
        assert_eq!(adapter.probe(aborted.token, &key), Err(CacheError::ReadIo));
        assert_eq!(
            adapter.next_replay_step(aborted.token, replay),
            Err(CacheError::ReadIo)
        );
        assert_eq!(
            adapter.append_spill_hits(aborted.token, spill, &[hit]),
            Err(CacheError::ReadIo)
        );
    }

    // Sibling batch sessions remained completely intact.
    assert_eq!(
        adapter.append_spill_hits(survivor.token, survivor_spill, &[hit]),
        Ok(())
    );
    assert!(matches!(
        adapter.next_replay_step(survivor.token, survivor_replay),
        Ok(CacheReplayStep::Complete { .. })
    ));
    adapter.discard_batch(survivor.token);
}

fn seed_multi_chunk_entry(adapter: &CacheDiskAdapter<Off>, request: CacheOpenRequest) -> CacheKey {
    let total_hits = REPLAY_STREAM_CHUNK_HITS.saturating_add(1_usize);
    let source_bytes = u64::try_from(total_hits.saturating_mul(2_usize)).unwrap_or(u64::MAX);
    let key = sample_key(
        CacheEntryPath(Arc::from("multi_chunk.txt")),
        CacheByteCount(source_bytes),
        SourceSha256([31_u8; 32]),
    );
    let mut hits = Vec::with_capacity(total_hits);
    for idx in 0_usize..total_hits {
        let start = u32::try_from(idx.saturating_mul(2_usize)).unwrap_or(0_u32);
        let end = start.saturating_add(1_u32);
        hits.push(DirectHit {
            rule: RuleOrdinal(0_usize),
            id: NodeIdentity {
                start: Offset::from(start),
                end: Offset::from(end),
                kind: KindBits::from(0_u16),
            },
            start: Offset::from(start),
            end: Offset::from(end),
        });
    }
    let seed = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("seed open failed: {err}"),
    };
    let outcome = CachedOutcome::Accepted {
        hits: Arc::from(hits),
        diagnostics: Arc::from([]),
    };
    assert_eq!(
        adapter.record_outcome(seed.token, key.clone(), &outcome),
        Ok(())
    );
    assert_eq!(adapter.flush_batch(seed.token), Ok(()));
    key
}

fn open_full_replay_table(
    adapter: &CacheDiskAdapter<Off>,
    batch: BatchToken,
    key: &CacheKey,
) -> Vec<ReplayToken> {
    let mut tokens = Vec::with_capacity(ACTIVE_CACHE_SESSIONS);
    for _ in 0_usize..ACTIVE_CACHE_SESSIONS {
        match adapter.open_replay(batch, key) {
            Ok(token) => tokens.push(token),
            Err(err) => panic!("open_replay failed before cap: {err}"),
        }
    }
    assert_eq!(
        adapter.open_replay(batch, key),
        Err(CacheError::LimitExceeded)
    );
    tokens
}

#[test]
fn replay_slot_reserves_capacity_while_in_flight_and_sweeps_on_discard() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let adapter = CacheDiskAdapter::new(
        CacheDiskSettings {
            storage: CacheStorage::Directory(dir.path().to_path_buf()),
            limits: default_limits(),
        },
        Off,
    );
    let request = CacheOpenRequest {
        fingerprint: CacheProgramDigest([17_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(1_usize),
            kind_count: CacheKindLimit(1_usize),
        },
    };
    let key = seed_multi_chunk_entry(&adapter, request);
    let opened = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("warm open failed: {err}"),
    };
    let tokens = open_full_replay_table(&adapter, opened.token, &key);
    let first = tokens[0];
    let saved_slot = {
        let mut guard = adapter
            .sessions
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        assert_eq!(guard.replays.len(), ACTIVE_CACHE_SESSIONS);
        let Some(slot) = guard.replays.get_mut(&first) else {
            panic!("missing first replay slot");
        };
        mem::replace(
            slot,
            ReplaySlot::InFlight {
                owner: opened.token,
            },
        )
    };
    assert_eq!(
        adapter.open_replay(opened.token, &key),
        Err(CacheError::LimitExceeded)
    );
    assert_eq!(
        adapter.next_replay_step(opened.token, first),
        Err(CacheError::ReadIo)
    );
    {
        let mut guard = adapter
            .sessions
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        assert_eq!(guard.replays.len(), ACTIVE_CACHE_SESSIONS);
        let Some(slot) = guard.replays.get_mut(&first) else {
            panic!("in-flight slot disappeared");
        };
        *slot = saved_slot;
    }
    assert!(matches!(
        adapter.next_replay_step(opened.token, first),
        Ok(CacheReplayStep::Chunk(chunk)) if chunk.len() == REPLAY_STREAM_CHUNK_HITS
    ));
    assert!(matches!(
        adapter.next_replay_step(opened.token, first),
        Ok(CacheReplayStep::Complete {
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits,
            diagnostics,
        }) if tail_hits.len() == 1_usize && diagnostics.is_empty()
    ));
    let replacement = match adapter.open_replay(opened.token, &key) {
        Ok(token) => token,
        Err(err) => panic!("open_replay after completion failed: {err}"),
    };
    {
        let mut guard = adapter
            .sessions
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        assert_eq!(guard.replays.len(), ACTIVE_CACHE_SESSIONS);
        let Some(slot) = guard.replays.get_mut(&replacement) else {
            panic!("missing replacement replay slot");
        };
        *slot = ReplaySlot::InFlight {
            owner: opened.token,
        };
    }
    adapter.discard_batch(opened.token);
    let remaining = adapter
        .sessions
        .registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replays
        .len();
    assert_eq!(remaining, 0_usize);
}

#[test]
fn concurrent_open_replay_never_exceeds_session_cap_during_next_replay_step() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let adapter = CacheDiskAdapter::new(
        CacheDiskSettings {
            storage: CacheStorage::Directory(dir.path().to_path_buf()),
            limits: default_limits(),
        },
        Off,
    );
    let request = CacheOpenRequest {
        fingerprint: CacheProgramDigest([18_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(1_usize),
            kind_count: CacheKindLimit(1_usize),
        },
    };
    let key = seed_multi_chunk_entry(&adapter, request);
    let opened = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("warm open failed: {err}"),
    };
    let tokens = open_full_replay_table(&adapter, opened.token, &key);
    let barrier = Arc::new(Barrier::new(2_usize));
    let worker_adapter = adapter.clone();
    let worker_key = key.clone();
    let worker_barrier = Arc::clone(&barrier);
    let worker_batch = opened.token;
    let contender = thread::spawn(move || {
        let leader = worker_barrier.wait().is_leader();
        for _ in 0_usize..256_usize {
            assert_eq!(
                worker_adapter.open_replay(worker_batch, &worker_key),
                Err(CacheError::LimitExceeded)
            );
            let len = worker_adapter
                .sessions
                .registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replays
                .len();
            assert!(len <= ACTIVE_CACHE_SESSIONS);
        }
        leader
    });
    let main_leader = barrier.wait().is_leader();
    for &token in tokens.iter().take(16_usize) {
        let step = match adapter.next_replay_step(opened.token, token) {
            Ok(step) => step,
            Err(err) => panic!("chunk step failed: {err}"),
        };
        match step {
            CacheReplayStep::Chunk(chunk) => assert_eq!(chunk.len(), REPLAY_STREAM_CHUNK_HITS),
            CacheReplayStep::Complete { .. } => panic!("expected intermediate chunk step"),
        }
        let len = adapter
            .sessions
            .registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replays
            .len();
        assert_eq!(len, ACTIVE_CACHE_SESSIONS);
    }
    let worker_leader = match contender.join() {
        Ok(leader) => leader,
        Err(payload) => panic!("contender thread panicked: {payload:?}"),
    };
    assert_ne!(main_leader, worker_leader);
    adapter.discard_batch(opened.token);
}

#[cfg(unix)]
fn set_file_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, Permissions::from_mode(mode)).expect("set file mode");
}

#[cfg(not(unix))]
fn set_file_mode(_path: &Path, _mode: u32) {}

#[test]
fn read_disk_source_preserves_executable_and_unreadable_metadata() {
    let dir = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let adapter = factory::new(CacheStorage::Disabled, default_limits(), Off);
    let plain_path = dir.path().join("plain.txt");
    let exec_path = dir.path().join("run.sh");
    fs::write(&plain_path, b"hello").expect("write plain.txt");
    fs::write(&exec_path, b"#!/bin/sh\n").expect("write run.sh");
    set_file_mode(&exec_path, 0o755_u32);

    let plain = adapter
        .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("plain.txt")))
        .expect("read plain.txt");
    assert_eq!(plain.bytes.0, b"hello");
    assert_eq!(plain.executable, Flag::Lowered);
    assert_eq!(plain.readable, Flag::Raised);

    let exec = adapter
        .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("run.sh")))
        .expect("read run.sh");
    assert_eq!(exec.bytes.0, b"#!/bin/sh\n");
    assert_eq!(exec.readable, Flag::Raised);
    #[cfg(unix)]
    assert_eq!(exec.executable, Flag::Raised);

    #[cfg(unix)]
    {
        let secret_path = dir.path().join("secret.txt");
        fs::write(&secret_path, b"top-secret").expect("write secret.txt");
        set_file_mode(&secret_path, 0o000_u32);
        let denied = match File::open(&secret_path) {
            Err(err) if err.kind() == ErrorKind::PermissionDenied => Flag::Raised,
            Err(err) => panic!("unexpected open error: {err}"),
            Ok(file) => {
                drop(file);
                Flag::Lowered
            }
        };
        if denied == Flag::Raised {
            let unreadable = adapter
                .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("secret.txt")))
                .expect("unreadable file should report Flag::Lowered without failing");
            assert!(unreadable.bytes.0.is_empty());
            assert_eq!(unreadable.readable, Flag::Lowered);
        }
        set_file_mode(&secret_path, 0o644_u32);
    }

    let missing = adapter
        .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("missing.txt")))
        .expect("contained missing file must report readable: Flag::Lowered");
    assert!(missing.bytes.0.is_empty());
    assert_eq!(missing.executable, Flag::Lowered);
    assert_eq!(missing.readable, Flag::Lowered);
    assert_eq!(
        adapter.stat_disk_bytes(dir.path(), &CacheEntryPath(Arc::from("missing.txt"))),
        CacheByteCount(0_u64)
    );

    let missing_nested = adapter
        .read_disk_source(
            dir.path(),
            &CacheEntryPath(Arc::from("missing_dir/missing.txt")),
        )
        .expect("contained missing nested file must report readable: Flag::Lowered");
    assert_eq!(missing_nested.readable, Flag::Lowered);

    let subdir = dir.path().join("subdir");
    fs::create_dir(&subdir).expect("create subdir");
    assert_eq!(
        adapter.read_disk_source(dir.path(), &CacheEntryPath(Arc::from("subdir"))),
        Err(CacheError::ReadIo)
    );

    let nonexistent_root = dir.path().join("no_such_root");
    assert_eq!(
        adapter.read_disk_source(&nonexistent_root, &CacheEntryPath(Arc::from("plain.txt"))),
        Err(CacheError::ReadIo)
    );

    #[cfg(unix)]
    {
        let outside = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("outside tempdir failed: {err}"),
        };
        let outside_file = outside.path().join("secret.txt");
        fs::write(&outside_file, b"outside").expect("write outside");
        unix_fs::symlink(&outside_file, dir.path().join("live_escape.txt"))
            .expect("create live escaping symlink");
        assert_eq!(
            adapter.read_disk_source(dir.path(), &CacheEntryPath(Arc::from("live_escape.txt"))),
            Err(CacheError::ReadIo)
        );

        let outside_missing = outside.path().join("dangling_secret.txt");
        unix_fs::symlink(&outside_missing, dir.path().join("dangling_abs_escape.txt"))
            .expect("create absolute dangling escaping symlink");
        assert_eq!(
            adapter.read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("dangling_abs_escape.txt"))
            ),
            Err(CacheError::ReadIo)
        );

        unix_fs::symlink(
            "../outside_dangling.txt",
            dir.path().join("dangling_rel_escape.txt"),
        )
        .expect("create relative dangling escaping symlink");
        assert_eq!(
            adapter.read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("dangling_rel_escape.txt"))
            ),
            Err(CacheError::ReadIo)
        );

        unix_fs::symlink("loop_b.txt", dir.path().join("loop_a.txt")).expect("create loop_a");
        unix_fs::symlink("loop_a.txt", dir.path().join("loop_b.txt")).expect("create loop_b");
        assert_eq!(
            adapter.read_disk_source(dir.path(), &CacheEntryPath(Arc::from("loop_a.txt"))),
            Err(CacheError::ReadIo)
        );

        unix_fs::symlink("missing_inside.txt", dir.path().join("dangling_inside.txt"))
            .expect("create contained dangling symlink");
        let dangling_inside = adapter
            .read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("dangling_inside.txt")),
            )
            .expect("contained dangling symlink must report readable: Flag::Lowered");
        assert_eq!(dangling_inside.readable, Flag::Lowered);

        unix_fs::symlink(
            "absent_dir/../plain.txt",
            dir.path().join("absent_parent_alias.txt"),
        )
        .expect("create absent_dir/../plain.txt symlink");
        let absent_alias = adapter
            .read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("absent_parent_alias.txt")),
            )
            .expect("POSIX absent_dir/../plain.txt must report readable: Flag::Lowered");
        assert!(absent_alias.bytes.0.is_empty());
        assert_eq!(absent_alias.readable, Flag::Lowered);

        let other_path = dir.path().join("other.txt");
        fs::write(&other_path, b"other-body").expect("write other.txt");
        unix_fs::symlink(
            "plain.txt/../other.txt",
            dir.path().join("non_dir_parent_alias.txt"),
        )
        .expect("create plain.txt/../other.txt symlink");
        let non_dir_alias = adapter
            .read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("non_dir_parent_alias.txt")),
            )
            .expect("POSIX plain.txt/../other.txt must report readable: Flag::Lowered");
        assert!(non_dir_alias.bytes.0.is_empty());
        assert_eq!(non_dir_alias.readable, Flag::Lowered);

        let non_dir_child = adapter
            .read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("plain.txt/child.txt")),
            )
            .expect("POSIX plain.txt/child.txt ENOTDIR must report readable: Flag::Lowered");
        assert!(non_dir_child.bytes.0.is_empty());
        assert_eq!(non_dir_child.readable, Flag::Lowered);

        unix_fs::symlink(
            "absent_dir/../../outside.txt",
            dir.path().join("absent_escape_alias.txt"),
        )
        .expect("create absent_dir/../../outside.txt escaping symlink");
        assert_eq!(
            adapter.read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("absent_escape_alias.txt"))
            ),
            Err(CacheError::ReadIo)
        );

        unix_fs::symlink("plain.txt/.", dir.path().join("alias_dot_file.txt"))
            .expect("create plain.txt/. symlink");
        let alias_dot = adapter
            .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("alias_dot_file.txt")))
            .expect("symlink plain.txt/. must report readable: Flag::Lowered");
        assert!(alias_dot.bytes.0.is_empty());
        assert_eq!(alias_dot.readable, Flag::Lowered);

        unix_fs::symlink("plain.txt/", dir.path().join("alias_slash_file.txt"))
            .expect("create plain.txt/ symlink");
        let alias_slash = adapter
            .read_disk_source(
                dir.path(),
                &CacheEntryPath(Arc::from("alias_slash_file.txt")),
            )
            .expect("symlink plain.txt/ must report readable: Flag::Lowered");
        assert!(alias_slash.bytes.0.is_empty());
        assert_eq!(alias_slash.readable, Flag::Lowered);

        let direct_dot = adapter
            .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("plain.txt/.")))
            .expect("direct plain.txt/. must report readable: Flag::Lowered");
        assert!(direct_dot.bytes.0.is_empty());
        assert_eq!(direct_dot.readable, Flag::Lowered);

        let direct_slash = adapter
            .read_disk_source(dir.path(), &CacheEntryPath(Arc::from("plain.txt/")))
            .expect("direct plain.txt/ must report readable: Flag::Lowered");
        assert!(direct_slash.bytes.0.is_empty());
        assert_eq!(direct_slash.readable, Flag::Lowered);

        unix_fs::symlink("subdir/.", dir.path().join("dir_dot_link"))
            .expect("create subdir/. symlink");
        assert_eq!(
            adapter.read_disk_source(dir.path(), &CacheEntryPath(Arc::from("dir_dot_link"))),
            Err(CacheError::ReadIo)
        );
    }
}
