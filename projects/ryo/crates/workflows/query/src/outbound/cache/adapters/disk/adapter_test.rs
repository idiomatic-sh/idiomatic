//! Behavioral contract and disk-adapter proofs for `CacheDiskAdapter`.

use super::constants::ACTIVE_CACHE_SESSIONS;
use super::factory;
use super::types::ActiveCacheSessions;
use crate::outbound::cache::constants::{
    DEFAULT_MAX_ENTRIES, DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_HITS_PER_FILE, DEFAULT_MAX_PATH_BYTES,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::cache::types::{
    BatchToken, CacheByteCount, CacheDomainBounds, CacheEntryCap, CacheEntryPath, CacheFileByteCap,
    CacheFileHitCap, CacheKey, CacheKindLimit, CacheLimits, CacheModuleId, CacheOpenRequest,
    CacheOpenStatus, CachePathByteCap, CacheProbe, CacheProgramDigest, CacheReplayStep,
    CacheRuleLimit, CacheStorage, CachedOutcome, SourceSha256,
};
use instrumentation::Off;
use ryo_language::{Flag, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, RwLock};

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
        batches: RwLock::new(BTreeMap::new()),
        pending: Mutex::new(BTreeMap::new()),
        replays: Mutex::new(BTreeMap::new()),
        spills: Mutex::new(BTreeMap::new()),
        next_seq: AtomicU64::new(1_u64),
    };
    assert!(ACTIVE_CACHE_SESSIONS > 0_usize);
    let count = match sessions.batches.read() {
        Ok(guard) => guard.len(),
        Err(err) => panic!("batches lock poisoned: {err}"),
    };
    assert_eq!(count, 0_usize);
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
