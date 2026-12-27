//! Lazy on-disk `pread` indexing, R6.08 rejection-with-lexical-hits, metadata invalidation,
//! and streaming sink tests migrated into the canonical `ryo-query` workflow crate.

use super::cache::{
    self, CacheLimits, CacheLookup, CacheProbe, CacheTable, CachedOutcome, encode_table,
    file_key_with_meta,
};
use super::errors::{CacheError, QueryError};
use super::fixtures::{self, MockSyntaxProvider};
use super::interface::{FileLoaderPort, QuerySinkPort, StreamingQueryUseCase as _};
use super::types::{
    BatchBytes, BatchCache, BatchPath, CacheDisposition, CacheLoadOutcome, ExecutionWorkers,
    FileContextMeta, FileDelivery, FileIndex, LoadedSourceFile, ProfileRecording, StreamFileEntry,
    StreamQueryRequest,
};
use instrumentation::Off;
use ryo_language::{ByteSpan, Flag, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex};

/// Construct a sample `DirectHit` at byte range `[start, end)`.
fn sample_hit(start: u32, end: u32) -> DirectHit {
    DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(start),
            end: Offset::from(end),
            kind: KindBits::from(1_u16),
        },
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

#[test]
fn rejected_entries_preserve_independent_acceptance_and_lexical_hits_across_pread_replay() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-r608",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let temp = tempfile::tempdir().expect("tempdir");

    let key_rej_with_hit = file_key_with_meta(
        "bad_bidi.demo",
        b"if True print(1) # bidi",
        &FileContextMeta::standard(),
    )
    .expect("key");
    let key_rej_empty = file_key_with_meta(
        "bad_plain.demo",
        b"if True print(1)",
        &FileContextMeta::standard(),
    )
    .expect("key");
    let key_acc_empty =
        file_key_with_meta("ok.demo", b"x = 1\n", &FileContextMeta::standard()).expect("key");

    let lex_hit = sample_hit(17_u32, 23_u32);
    let diag = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(2_u32),
    };
    let dir = BatchCache::Directory(temp.path().to_path_buf());
    let mut table = CacheTable::load(&dir, fp, domain).expect("cold load");
    assert_eq!(table.load_outcome(), CacheLoadOutcome::Created);
    table
        .insert_batch(vec![
            (
                key_rej_with_hit.clone(),
                CachedOutcome::Rejected {
                    hits: Arc::from([lex_hit]),
                    diagnostics: Arc::from([diag]),
                },
            ),
            (
                key_rej_empty.clone(),
                CachedOutcome::Rejected {
                    hits: Arc::from([]),
                    diagnostics: Arc::from([]),
                },
            ),
            (
                key_acc_empty.clone(),
                CachedOutcome::Accepted {
                    hits: Arc::from([]),
                    diagnostics: Arc::from([]),
                },
            ),
        ])
        .expect("insert");
    table.flush(fp).expect("flush");

    let reloaded = CacheTable::load(&dir, fp, domain).expect("reload");
    assert_eq!(reloaded.load_outcome(), CacheLoadOutcome::Loaded);
    assert_eq!(
        reloaded.get(&key_rej_with_hit).expect("lookup rej+hit"),
        CacheLookup::Hit(CachedOutcome::Rejected {
            hits: Arc::from([lex_hit]),
            diagnostics: Arc::from([diag]),
        })
    );
    assert_eq!(
        reloaded.get(&key_rej_empty).expect("lookup rej+empty"),
        CacheLookup::Hit(CachedOutcome::Rejected {
            hits: Arc::from([]),
            diagnostics: Arc::from([]),
        })
    );
    assert_eq!(
        reloaded.get(&key_acc_empty).expect("lookup acc+empty"),
        CacheLookup::Hit(CachedOutcome::Accepted {
            hits: Arc::from([]),
            diagnostics: Arc::from([]),
        })
    );
}

#[test]
fn toggling_executable_readability_or_module_invalidates_cache_key() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-meta-key",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let temp = tempfile::tempdir().expect("tempdir");
    let src = b"#!/usr/bin/env python3\nx = 1\n";

    let non_exec = file_key_with_meta(
        "script.py",
        src,
        &FileContextMeta {
            executable: Flag::Lowered,
            readable: Flag::Raised,
            module: Box::from("pkg.script"),
        },
    )
    .expect("k");
    let exec = file_key_with_meta(
        "script.py",
        src,
        &FileContextMeta {
            executable: Flag::Raised,
            readable: Flag::Raised,
            module: Box::from("pkg.script"),
        },
    )
    .expect("k");
    let unreadable = file_key_with_meta(
        "script.py",
        src,
        &FileContextMeta {
            executable: Flag::Lowered,
            readable: Flag::Lowered,
            module: Box::from("pkg.script"),
        },
    )
    .expect("k");
    let diff_mod = file_key_with_meta(
        "script.py",
        src,
        &FileContextMeta {
            executable: Flag::Lowered,
            readable: Flag::Raised,
            module: Box::from("other.script"),
        },
    )
    .expect("k");

    assert_ne!(non_exec, exec);
    assert_ne!(non_exec, unreadable);
    assert_ne!(non_exec, diff_mod);

    let hit = DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(22_u32),
            kind: KindBits::from(1_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(22_u32),
    };
    let mut table = CacheTable::load(
        &BatchCache::Directory(temp.path().to_path_buf()),
        fp,
        domain,
    )
    .expect("cold load");
    table
        .insert_batch(vec![(
            non_exec.clone(),
            CachedOutcome::Accepted {
                hits: Arc::from([hit]),
                diagnostics: Arc::from([]),
            },
        )])
        .expect("insert");
    table.flush(fp).expect("flush");

    let reloaded = CacheTable::load(
        &BatchCache::Directory(temp.path().to_path_buf()),
        fp,
        domain,
    )
    .expect("reload");
    assert!(matches!(reloaded.get(&non_exec), Ok(CacheLookup::Hit(_))));
    assert_eq!(reloaded.get(&exec).expect("miss"), CacheLookup::Miss);
    assert_eq!(reloaded.get(&unreadable).expect("miss"), CacheLookup::Miss);
    assert_eq!(reloaded.get(&diff_mod).expect("miss"), CacheLookup::Miss);
}

#[test]
fn lazy_pread_index_replaces_large_superseded_entries_and_rejects_tampering() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-lazy-pread",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let temp = tempfile::tempdir().expect("tempdir");
    let cache_file = temp
        .path()
        .join(format!("{}.ryocache", cache::hex_digest(fp.as_bytes())));

    let big_src = vec![b'a'; 2_000_000_usize];
    let unchanged_src = b"fn stay { 1 }";
    let edited_src = b"fn edited { 2 }";

    let key_unchanged =
        file_key_with_meta("a_stay.demo", unchanged_src, &FileContextMeta::standard()).expect("k");
    let key_old =
        file_key_with_meta("b_big.demo", &big_src, &FileContextMeta::standard()).expect("k");
    let key_new =
        file_key_with_meta("b_big.demo", edited_src, &FileContextMeta::standard()).expect("k");

    let big_hits: Arc<[DirectHit]> = (0_u32..100_000_u32)
        .map(|i| sample_hit(i * 10_u32, i * 10_u32 + 5_u32))
        .collect();
    let small_hit = sample_hit(0_u32, 7_u32);
    let dir = BatchCache::Directory(temp.path().to_path_buf());
    let mut seed = BTreeMap::new();
    drop(seed.insert(
        key_unchanged.clone(),
        CachedOutcome::Accepted {
            hits: Arc::from([small_hit]),
            diagnostics: Arc::from([]),
        },
    ));
    drop(seed.insert(
        key_old.clone(),
        CachedOutcome::Accepted {
            hits: big_hits,
            diagnostics: Arc::from([]),
        },
    ));
    let raw = encode_table(&seed, fp, CacheLimits::DEFAULT).expect("encode seed");
    assert!(raw.len() > 2 * 1024 * 1024, "seed must exceed 2 MiB");
    fs::write(&cache_file, &raw).expect("write seed");

    let mut table = CacheTable::load(&dir, fp, domain).expect("lazy load");
    assert!(matches!(
        table.probe(&key_old),
        CacheProbe::Hit {
            estimated_decode_bytes
        } if estimated_decode_bytes > 1_000_000_u64
    ));
    assert!(matches!(table.get(&key_unchanged), Ok(CacheLookup::Hit(_))));
    assert_eq!(table.get(&key_new).expect("miss"), CacheLookup::Miss);

    table
        .insert_batch(vec![(
            key_new.clone(),
            CachedOutcome::Accepted {
                hits: Arc::from([small_hit]),
                diagnostics: Arc::from([]),
            },
        )])
        .expect("insert replacement");
    table.flush(fp).expect("streaming merge flush");

    let reloaded = CacheTable::load(&dir, fp, domain).expect("reload merged");
    assert_eq!(
        reloaded.get(&key_old).expect("old evicted"),
        CacheLookup::Miss
    );
    assert!(matches!(
        reloaded.get(&key_unchanged),
        Ok(CacheLookup::Hit(_))
    ));
    assert!(matches!(reloaded.get(&key_new), Ok(CacheLookup::Hit(_))));

    let mut corrupt = fs::read(&cache_file).expect("read");
    let last = corrupt.len() - 1_usize;
    corrupt[last] ^= 0xff_u8;
    fs::write(&cache_file, &corrupt).expect("write corrupt");
    assert_eq!(
        CacheTable::load(&dir, fp, domain).err(),
        Some(CacheError::Corrupt)
    );
}

/// Test loader serving in-memory source buffers by file index.
struct MapLoader(Vec<Vec<u8>>);

impl FileLoaderPort for MapLoader {
    fn load_file(
        &self,
        index: FileIndex,
        _path: &BatchPath,
    ) -> Result<LoadedSourceFile, QueryError> {
        let Some(bytes) = self.0.get(index.0) else {
            return Err(QueryError::LoaderFailed);
        };
        Ok(LoadedSourceFile {
            source: BatchBytes(bytes.clone()),
            meta: FileContextMeta::standard(),
        })
    }
}

/// Test sink capturing every streaming file delivery in arrival order.
struct CaptureSink(Mutex<Vec<FileDelivery>>);

impl QuerySinkPort for CaptureSink {
    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        self.0.lock().expect("lock").push(delivery);
        Ok(())
    }
}

#[test]
fn streaming_query_delivers_live_and_replayed_files_with_disjoint_index_tracking() {
    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-stream-sink",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let temp = tempfile::tempdir().expect("tempdir");
    let mut runner = crate::factory::new_parallel(
        sealed,
        ExecutionWorkers::Single,
        BatchCache::Directory(temp.path().to_path_buf()),
        Off,
    );

    let entries = vec![
        StreamFileEntry {
            path: BatchPath(String::from("a.demo")),
            estimated_bytes: 10_u64,
        },
        StreamFileEntry {
            path: BatchPath(String::from("b.demo")),
            estimated_bytes: 15_u64,
        },
    ];
    let loader_cold = MapLoader(vec![b"fn a { 1 }".to_vec(), b"SYNTAX_ERROR!!!".to_vec()]);
    let sink_cold = CaptureSink(Mutex::new(Vec::new()));
    let cold = runner
        .query_stream(
            StreamQueryRequest {
                files: entries.clone(),
                recording: ProfileRecording::On,
            },
            &loader_cold,
            &sink_cold,
        )
        .expect("cold stream run");
    assert_eq!(cold.cache_load, CacheLoadOutcome::Created);
    assert_eq!(
        cold.live_file_indices,
        vec![FileIndex(0_usize), FileIndex(1_usize)]
    );
    assert_eq!(cold.replayed_file_indices, Vec::new());
    assert_eq!(cold.stats.files_executed, 2_usize);
    assert_eq!(cold.stats.files_from_cache, 0_usize);
    assert_eq!(cold.stats.files_rejected, 1_usize);
    assert_eq!(cold.stats.files_rejected_live, 1_usize);
    let cold_deliveries = sink_cold.0.into_inner().expect("unlock");
    assert_eq!(cold_deliveries.len(), 2_usize);
    assert_eq!(cold_deliveries[0].cache_disposition, CacheDisposition::Live);
    assert_eq!(cold_deliveries[0].acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(cold_deliveries[0].hits.len(), 1_usize);
    assert_eq!(cold_deliveries[1].acceptance, SyntaxAcceptance::Rejected);

    // Warm replay: both files replayed from lazy `pread` cache with 0 live executions.
    let sink_warm = CaptureSink(Mutex::new(Vec::new()));
    let warm = runner
        .query_stream(
            StreamQueryRequest {
                files: entries,
                recording: ProfileRecording::On,
            },
            &loader_cold,
            &sink_warm,
        )
        .expect("warm stream run");
    assert_eq!(warm.cache_load, CacheLoadOutcome::Loaded);
    assert_eq!(warm.live_file_indices, Vec::new());
    assert_eq!(
        warm.replayed_file_indices,
        vec![FileIndex(0_usize), FileIndex(1_usize)]
    );
    assert_eq!(warm.stats.files_executed, 0_usize);
    assert_eq!(warm.stats.files_from_cache, 2_usize);
    assert_eq!(warm.stats.files_rejected, 1_usize);
    assert_eq!(warm.stats.files_rejected_live, 0_usize);
    let warm_deliveries = sink_warm.0.into_inner().expect("unlock");
    assert_eq!(warm_deliveries.len(), 2_usize);
    assert_eq!(
        warm_deliveries[0].cache_disposition,
        CacheDisposition::Replayed
    );
    assert_eq!(warm_deliveries[1].acceptance, SyntaxAcceptance::Rejected);
}
