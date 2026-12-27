//! Security, corruption, bounds, retention, identity-domain, and concurrent-writer tests for packed warm cache.

use super::cache::{
    self, CacheKey, CacheLimits, CacheLookup, CacheTable, CachedOutcome, decode_table,
    encode_table, file_key,
};
use super::errors::{CacheError, QueryError};
use super::fixtures::{self, MockSyntaxProvider};
use super::interface::QueryUseCase as _;
use super::types::{
    BatchBytes, BatchCache, BatchPath, CacheIdentityDomain, ExecutionWorkers, ProfileRecording,
    QueryRequest, SourceFile,
};
use instrumentation::Off;
use ryo_language::{ByteSpan, Flag, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::thread;

/// Build a valid packed v4 cache buffer with custom raw entries (allowing duplicate keys in tests).
fn pack_raw_entries(fp: &[u8; 32], raw_entries: &[(&CacheKey, &CachedOutcome)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RYOC0004");
    out.extend_from_slice(fp);
    out.extend_from_slice(&(u64::try_from(raw_entries.len()).expect("len")).to_le_bytes());
    for (key, outcome) in raw_entries {
        out.extend_from_slice(&(u32::try_from(key.path.len()).expect("plen")).to_le_bytes());
        out.extend_from_slice(key.path.as_bytes());
        out.extend_from_slice(&key.source_len.to_le_bytes());
        out.extend_from_slice(&key.source_sha256);
        out.push(u8::from(key.executable == Flag::Raised));
        out.push(u8::from(key.readable == Flag::Raised));
        out.extend_from_slice(&(u32::try_from(key.module.len()).expect("mlen")).to_le_bytes());
        out.extend_from_slice(key.module.as_bytes());
        let (tag, hits, diagnostics) = match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => (0_u8, hits, diagnostics),
            CachedOutcome::Accepted { hits, diagnostics } => (1_u8, hits, diagnostics),
        };
        out.push(tag);
        out.extend_from_slice(&(u32::try_from(hits.len()).expect("hlen")).to_le_bytes());
        for hit in hits.iter() {
            out.extend_from_slice(&(u32::try_from(hit.rule.0).expect("rule")).to_le_bytes());
            out.extend_from_slice(&u32::from(hit.id.start).to_le_bytes());
            out.extend_from_slice(&u32::from(hit.id.end).to_le_bytes());
            out.extend_from_slice(&u16::from(hit.id.kind).to_le_bytes());
            out.extend_from_slice(&u32::from(hit.start).to_le_bytes());
            out.extend_from_slice(&u32::from(hit.end).to_le_bytes());
        }
        out.extend_from_slice(&(u32::try_from(diagnostics.len()).expect("dlen")).to_le_bytes());
        for diag in diagnostics.iter() {
            out.extend_from_slice(&u32::from(diag.start).to_le_bytes());
            out.extend_from_slice(&u32::from(diag.end).to_le_bytes());
        }
    }
    let checksum: [u8; 32] = Sha256::digest(&out).into();
    out.extend_from_slice(&checksum);
    out
}

#[test]
fn corrupt_cache_file_returns_explicit_cache_error_instead_of_silent_miss() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-corrupt",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let temp = tempfile::tempdir().expect("tempdir");
    let cache_file = temp
        .path()
        .join(format!("{}.ryocache", cache::hex_digest(fp.as_bytes())));
    fs::write(&cache_file, b"corrupt-bytes").expect("write corrupt cache file");

    let mut runner = crate::factory::new_parallel(
        sealed,
        ExecutionWorkers::Single,
        BatchCache::Directory(temp.path().to_path_buf()),
        Off,
    );
    let err = runner
        .query(QueryRequest {
            files: vec![SourceFile {
                path: BatchPath(String::from("a.demo")),
                source: BatchBytes(b"fn a { 1 }".to_vec()),
            }],
            recording: ProfileRecording::Off,
        })
        .expect_err("corrupt cache file must surface explicit error");
    assert_eq!(
        err,
        QueryError::Cache(CacheError::Corrupt),
        "corrupt cache must return QueryError::Cache(CacheError::Corrupt)"
    );
}

#[test]
fn decoder_rejects_duplicate_keys_and_invalid_hit_spans() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-validate",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    assert_eq!(domain.rule_count, 1_usize, "one rule in domain");
    assert_eq!(domain.kind_count, 4_usize, "four kinds in mock vocabulary");

    let key = file_key("a.demo", b"0123456789").expect("file key");
    let valid_hit = DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(1_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    };

    let dup_payload = pack_raw_entries(
        fp.as_bytes(),
        &[
            (
                &key,
                &CachedOutcome::Accepted {
                    hits: Arc::from([valid_hit]),
                    diagnostics: Arc::from([]),
                },
            ),
            (
                &key,
                &CachedOutcome::Rejected {
                    hits: Arc::from([]),
                    diagnostics: Arc::from([]),
                },
            ),
        ],
    );
    assert_eq!(
        decode_table(&dup_payload, fp, domain, CacheLimits::DEFAULT),
        Err(CacheError::DuplicateKey),
        "duplicate key in packed cache must fail with DuplicateKey"
    );

    let oob_payload = pack_raw_entries(
        fp.as_bytes(),
        &[(
            &key,
            &CachedOutcome::Accepted {
                hits: Arc::from([DirectHit {
                    start: Offset::from(4_u32),
                    end: Offset::from(50_u32),
                    ..valid_hit
                }]),
                diagnostics: Arc::from([]),
            },
        )],
    );
    assert_eq!(
        decode_table(&oob_payload, fp, domain, CacheLimits::DEFAULT),
        Err(CacheError::Corrupt),
        "out-of-bounds hit span must be rejected"
    );

    let rev_payload = pack_raw_entries(
        fp.as_bytes(),
        &[(
            &key,
            &CachedOutcome::Accepted {
                hits: Arc::from([DirectHit {
                    start: Offset::from(6_u32),
                    end: Offset::from(2_u32),
                    ..valid_hit
                }]),
                diagnostics: Arc::from([]),
            },
        )],
    );
    assert_eq!(
        decode_table(&rev_payload, fp, domain, CacheLimits::DEFAULT),
        Err(CacheError::Corrupt),
        "reversed hit span must be rejected"
    );
}

#[test]
fn decoder_rejects_out_of_domain_kinds_rules_and_diagnostics() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-domain",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let key = file_key("a.demo", b"0123456789").expect("file key");
    let valid_hit = DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(1_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    };

    let bad_kind_payload = pack_raw_entries(
        fp.as_bytes(),
        &[(
            &key,
            &CachedOutcome::Accepted {
                hits: Arc::from([DirectHit {
                    id: NodeIdentity {
                        start: Offset::from(0_u32),
                        end: Offset::from(4_u32),
                        kind: KindBits::from(99_u16),
                    },
                    ..valid_hit
                }]),
                diagnostics: Arc::from([]),
            },
        )],
    );
    assert_eq!(
        decode_table(&bad_kind_payload, fp, domain, CacheLimits::DEFAULT),
        Err(CacheError::Corrupt),
        "out-of-domain KindBits must be rejected"
    );

    let bad_rule_payload = pack_raw_entries(
        fp.as_bytes(),
        &[(
            &key,
            &CachedOutcome::Accepted {
                hits: Arc::from([DirectHit {
                    rule: RuleOrdinal(1_usize),
                    ..valid_hit
                }]),
                diagnostics: Arc::from([]),
            },
        )],
    );
    assert_eq!(
        decode_table(&bad_rule_payload, fp, domain, CacheLimits::DEFAULT),
        Err(CacheError::Corrupt),
        "rule ordinal >= rule_count must be rejected"
    );

    let bad_diag_payload = pack_raw_entries(
        fp.as_bytes(),
        &[(
            &key,
            &CachedOutcome::Rejected {
                hits: Arc::from([]),
                diagnostics: Arc::from([ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(99_u32),
                }]),
            },
        )],
    );
    assert_eq!(
        decode_table(&bad_diag_payload, fp, domain, CacheLimits::DEFAULT),
        Err(CacheError::Corrupt),
        "out-of-bounds diagnostic span must be rejected"
    );
}

#[test]
fn retention_prunes_superseded_versions_and_enforces_capacity_and_overflow() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-retention",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = CacheIdentityDomain {
        rule_count: 1_usize,
        kind_count: 4_usize,
    };
    let temp = tempfile::tempdir().expect("tempdir");
    let limits = CacheLimits {
        file_bytes: 64_usize * 1024_usize,
        entries: 2_usize,
        hits_per_file: 4_usize,
        path_bytes: 128_usize,
    };
    let mut table = CacheTable::load_with_limits(
        &BatchCache::Directory(temp.path().to_path_buf()),
        fp,
        domain,
        limits,
    )
    .expect("cold load succeeds");

    let empty_rejected = CachedOutcome::Rejected {
        hits: Arc::from([]),
        diagnostics: Arc::from([]),
    };
    let alpha_v1 = file_key("a.demo", b"v1").expect("key");
    let beta_v1 = file_key("b.demo", b"v1").expect("key");
    table
        .insert_batch(vec![
            (alpha_v1.clone(), empty_rejected.clone()),
            (beta_v1.clone(), empty_rejected.clone()),
        ])
        .expect("insert 2 entries");

    // Updating a.demo to v2 replaces a.demo v1 instead of growing to 3 entries.
    let alpha_v2 = file_key("a.demo", b"v2").expect("key");
    table
        .insert_batch(vec![(alpha_v2.clone(), empty_rejected.clone())])
        .expect("update a.demo replaces superseded version");
    assert!(
        matches!(table.get(&alpha_v1), Ok(CacheLookup::Miss)),
        "superseded version of a.demo must be evicted"
    );
    assert!(
        matches!(
            table.get(&alpha_v2),
            Ok(CacheLookup::Hit(CachedOutcome::Rejected { .. }))
        ),
        "new version of a.demo must be retained"
    );

    // Inserting c.demo evicts one stale entry to remain within entries == 2.
    let gamma_v1 = file_key("c.demo", b"v1").expect("key");
    table
        .insert_batch(vec![(gamma_v1.clone(), empty_rejected)])
        .expect("retention cap prunes stale entry");
    assert!(
        matches!(
            table.get(&gamma_v1),
            Ok(CacheLookup::Hit(CachedOutcome::Rejected { .. }))
        ),
        "newly inserted c.demo must remain"
    );

    // Encoding a hit whose rule ordinal exceeds u32::MAX must fail with EncodingOverflow on 64-bit.
    if usize::BITS > 32_u32 {
        let mut overflow_map = BTreeMap::new();
        let overflow_hit = DirectHit {
            rule: RuleOrdinal(usize::try_from(u32::MAX).expect("u32 fits usize") + 1_usize),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(1_u32),
                kind: KindBits::from(0_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(1_u32),
        };
        drop(overflow_map.insert(
            gamma_v1,
            CachedOutcome::Accepted {
                hits: Arc::from([overflow_hit]),
                diagnostics: Arc::from([]),
            },
        ));
        assert_eq!(
            encode_table(&overflow_map, fp, CacheLimits::DEFAULT),
            Err(CacheError::EncodingOverflow),
            "rule ordinal > u32::MAX must return EncodingOverflow instead of saturating"
        );
    }
}

#[test]
fn concurrent_cache_writers_preserve_all_disjoint_keys_with_zero_leftover_files() {
    let template = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-concurrent",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = template.fingerprint();
    let domain = template.domain();
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path().to_path_buf();

    thread::scope(|scope| {
        let mut handles = Vec::new();
        for worker_idx in 0_usize..8_usize {
            let dir_clone = dir.clone();
            let sealed_clone = template.clone();
            handles.push(scope.spawn(move || {
                let mut runner = crate::factory::new_parallel(
                    sealed_clone,
                    ExecutionWorkers::Single,
                    BatchCache::Directory(dir_clone),
                    Off,
                );
                let report = runner
                    .query(QueryRequest {
                        files: vec![SourceFile {
                            path: BatchPath(format!("src/concurrent_{worker_idx}.demo")),
                            source: BatchBytes(format!("fn f{worker_idx} {{ 1 }}").into_bytes()),
                        }],
                        recording: ProfileRecording::Off,
                    })
                    .expect("concurrent cache writer must succeed");
                assert_eq!(report.files.len(), 1_usize, "one finding per worker");
            }));
        }
        for handle in handles {
            handle.join().expect("writer thread joined cleanly");
        }
    });

    // Collect every directory entry explicitly without swallowing any ReadDir error (R3-P2-01).
    let dir_entries: Vec<_> = fs::read_dir(&dir)
        .expect("read cache dir")
        .collect::<Result<Vec<_>, _>>()
        .expect("every cache directory entry must be readable");
    let leftover_tmp: Vec<_> = dir_entries
        .iter()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect();
    assert!(
        leftover_tmp.is_empty(),
        "no leftover .tmp files may remain after concurrent writes: {leftover_tmp:?}"
    );
    // Persistent OS-kernel `.lock` file is never unlinked (eliminates unlink races), and is unlocked cleanly.
    let lock_path = dir.join(format!(
        ".{}.ryocache.lock",
        cache::hex_digest(fp.as_bytes())
    ));
    let lock_file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .expect("open persistent kernel lock file");
    lock_file
        .try_lock()
        .expect("persistent OS-kernel lock must be released cleanly after all writers complete");
    lock_file.unlock().expect("unlock verification handle");

    // Every single disjoint key written by all 8 concurrent writers MUST survive on disk (R2-P1-12).
    let table = CacheTable::load(&BatchCache::Directory(dir), fp, domain)
        .expect("final persisted cache file must decode cleanly");
    assert_eq!(table.is_active(), Flag::Raised, "active cache");
    for worker_idx in 0_usize..8_usize {
        let path = format!("src/concurrent_{worker_idx}.demo");
        let body = format!("fn f{worker_idx} {{ 1 }}");
        let key = file_key(&path, body.as_bytes()).expect("file key");
        match table.get(&key).expect("pread lookup succeeds") {
            CacheLookup::Hit(CachedOutcome::Accepted { hits, diagnostics }) => {
                assert_eq!(
                    hits.len(),
                    1_usize,
                    "concurrent key `{path}` must retain its exact finding"
                );
                assert_eq!(
                    diagnostics.len(),
                    0_usize,
                    "accepted file has 0 diagnostics"
                );
            }
            CacheLookup::Hit(CachedOutcome::Rejected { .. }) => {
                panic!("concurrent key `{path}` must be accepted, not rejected");
            }
            CacheLookup::Miss => {
                panic!("lost update: concurrent key `{path}` missing from final persisted cache");
            }
        }
    }
}

#[test]
fn warm_cache_replay_accurately_accounts_stats_profile_and_instrumentation_counts() {
    use super::types::RecordedProfile;
    use instrumentation::{
        CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct CountProbe {
        recorded: Arc<Mutex<Vec<(CountName, CountAmount)>>>,
    }

    impl Instruments for CountProbe {
        type Start = ();
        fn enter(&self, _point: PointName) -> Self::Start {}
        fn leave(&self, (): Self::Start, counts: &[MeasurementCount]) {
            let mut guard = self.recorded.lock().expect("lock probe");
            for item in counts {
                guard.push((item.name, item.value));
            }
        }
        fn measure_leaf<T>(&self, _point: PointName, operation: impl FnOnce() -> T) -> T {
            operation()
        }
        fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
    }

    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-replay-accounting",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let temp = tempfile::tempdir().expect("tempdir");
    let probe = CountProbe::default();
    let mut runner = crate::factory::new_parallel(
        sealed,
        ExecutionWorkers::Single,
        BatchCache::Directory(temp.path().to_path_buf()),
        probe.clone(),
    );
    let req = QueryRequest {
        files: vec![
            SourceFile {
                path: BatchPath(String::from("a.demo")),
                source: BatchBytes(b"fn a { 1 }".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("b.demo")),
                source: BatchBytes(b"fn b { 2 }".to_vec()),
            },
        ],
        recording: ProfileRecording::On,
    };

    let cold = runner.query(req.clone()).expect("cold run");
    assert_eq!(cold.stats.files_executed, 2_usize);
    assert_eq!(cold.stats.files_from_cache, 0_usize);
    probe.recorded.lock().expect("lock").clear();

    let warm = runner.query(req).expect("warm replay");
    assert_eq!(warm.stats.files_executed, 0_usize);
    assert_eq!(warm.stats.files_from_cache, 2_usize);
    let RecordedProfile::Recorded(prof) = warm.profile else {
        panic!("expected recorded profile on warm replay");
    };
    assert_eq!(prof.files_seen.0, 2_usize, "warm replay records files_seen");
    assert_eq!(prof.files_parsed.0, 0_usize, "warm replay parses 0 files");
    assert_eq!(
        prof.emitted_hits.0, 2_usize,
        "warm replay accounts emitted_hits honestly"
    );
    let counts = probe.recorded.lock().expect("lock").clone();
    assert!(
        counts.contains(&(CountName::from("files_executed"), CountAmount::from(0_u64))),
        "instrumentation exposes files_executed == 0 on warm replay: {counts:?}"
    );
    assert!(
        counts.contains(&(
            CountName::from("files_from_cache"),
            CountAmount::from(2_u64)
        )),
        "instrumentation exposes files_from_cache == 2 on warm replay: {counts:?}"
    );
}

#[test]
fn streaming_flush_matches_encode_table_bit_for_bit_and_enforces_file_limit() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-stream-flush",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let temp = tempfile::tempdir().expect("tempdir");
    let key_a = file_key("a.demo", b"fn a { 1 }").expect("key a");
    let key_b = file_key("b.demo", b"broken").expect("key b");
    let outcome_a = CachedOutcome::Accepted {
        hits: Arc::from([DirectHit {
            rule: RuleOrdinal(0_usize),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(10_u32),
                kind: KindBits::from(1_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(10_u32),
        }]),
        diagnostics: Arc::from([]),
    };
    let outcome_b = CachedOutcome::Rejected {
        hits: Arc::from([]),
        diagnostics: Arc::from([ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(6_u32),
        }]),
    };

    let mut table = CacheTable::load(
        &BatchCache::Directory(temp.path().to_path_buf()),
        fp,
        domain,
    )
    .expect("cold load");
    table
        .insert_batch(vec![
            (key_a.clone(), outcome_a.clone()),
            (key_b.clone(), outcome_b.clone()),
        ])
        .expect("insert");
    table.flush(fp).expect("streaming flush succeeds");

    let cache_file = temp
        .path()
        .join(format!("{}.ryocache", cache::hex_digest(fp.as_bytes())));
    let on_disk = fs::read(&cache_file).expect("read flushed cache file");

    let mut expected_map = BTreeMap::new();
    drop(expected_map.insert(key_a.clone(), outcome_a.clone()));
    drop(expected_map.insert(key_b, outcome_b));
    let expected_bytes = encode_table(&expected_map, fp, CacheLimits::DEFAULT).expect("encode");
    assert_eq!(
        on_disk, expected_bytes,
        "streaming flush must be bit-for-bit identical to encode_table"
    );

    // Enforcing a tiny file_bytes limit fails with LimitExceeded and leaves zero .tmp files.
    let tiny_dir = tempfile::tempdir().expect("tiny tempdir");
    let tiny_limits = CacheLimits {
        file_bytes: 64_usize,
        ..CacheLimits::DEFAULT
    };
    let mut tiny_table = CacheTable::load_with_limits(
        &BatchCache::Directory(tiny_dir.path().to_path_buf()),
        fp,
        domain,
        tiny_limits,
    )
    .expect("load tiny");
    tiny_table
        .insert_batch(vec![(key_a, outcome_a)])
        .expect("insert tiny");
    assert_eq!(
        tiny_table.flush(fp),
        Err(CacheError::LimitExceeded),
        "streaming flush must reject payload exceeding file_bytes limit"
    );
    let leftover_tmp: Vec<_> = fs::read_dir(tiny_dir.path())
        .expect("read tiny dir")
        .collect::<Result<Vec<_>, _>>()
        .expect("entries")
        .into_iter()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect();
    assert!(
        leftover_tmp.is_empty(),
        "failed streaming flush must leave zero .tmp files: {leftover_tmp:?}"
    );
}

#[test]
fn streaming_load_verifies_checksum_trailing_bytes_and_file_size_limit() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-stream-load",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let temp = tempfile::tempdir().expect("tempdir");
    let cache_file = temp
        .path()
        .join(format!("{}.ryocache", cache::hex_digest(fp.as_bytes())));

    let key_a = file_key("a.demo", b"fn a { 1 }").expect("key a");
    let key_b = file_key("b.demo", b"fn b { 2 }").expect("key b");
    let outcome = CachedOutcome::Accepted {
        hits: Arc::from([DirectHit {
            rule: RuleOrdinal(0_usize),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(10_u32),
                kind: KindBits::from(1_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(10_u32),
        }]),
        diagnostics: Arc::from([]),
    };

    let mut table = CacheTable::load(
        &BatchCache::Directory(temp.path().to_path_buf()),
        fp,
        domain,
    )
    .expect("cold load");
    table
        .insert_batch(vec![
            (key_a.clone(), outcome.clone()),
            (key_b.clone(), outcome.clone()),
        ])
        .expect("insert");
    table.flush(fp).expect("flush");

    // Clean streaming round-trip load succeeds and preserves every entry.
    let reloaded = CacheTable::load(
        &BatchCache::Directory(temp.path().to_path_buf()),
        fp,
        domain,
    )
    .expect("streaming reload succeeds");
    assert!(matches!(reloaded.get(&key_a), Ok(CacheLookup::Hit(_))));
    assert!(matches!(reloaded.get(&key_b), Ok(CacheLookup::Hit(_))));

    let valid_bytes = fs::read(&cache_file).expect("read flushed file");

    // Enforcing a file_bytes cap smaller than the file rejects on streaming load.
    let tight = CacheLimits {
        file_bytes: valid_bytes.len().saturating_sub(1_usize),
        ..CacheLimits::DEFAULT
    };
    assert_eq!(
        CacheTable::load_with_limits(
            &BatchCache::Directory(temp.path().to_path_buf()),
            fp,
            domain,
            tight,
        )
        .err(),
        Some(CacheError::LimitExceeded),
        "oversized cache file must fail streaming load with LimitExceeded"
    );

    // Flipping 1 bit in the trailing SHA-256 fails streaming load with Corrupt.
    let mut bad_ck = valid_bytes.clone();
    let last = bad_ck.len() - 1_usize;
    bad_ck[last] ^= 0x01_u8;
    let mut trailing = valid_bytes.clone();
    trailing.push(0_u8);
    let truncated = &valid_bytes[..valid_bytes.len() - 1_usize];
    for (label, payload) in [
        ("tampered trailing checksum", bad_ck.as_slice()),
        ("trailing byte after checksum", trailing.as_slice()),
        ("truncated checksum", truncated),
    ] {
        fs::write(&cache_file, payload).expect(label);
        assert_eq!(
            CacheTable::load(
                &BatchCache::Directory(temp.path().to_path_buf()),
                fp,
                domain
            )
            .err(),
            Some(CacheError::Corrupt),
            "{label} must fail streaming load with Corrupt"
        );
    }
}
