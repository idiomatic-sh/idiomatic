//! Concurrency and deadlock-freedom tests for `InFlightByteBudget` in parallel batch execution.

use super::scheduler::{InFlightByteBudget, MAX_INFLIGHT_BYTES};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

#[test]
fn in_flight_byte_budget_admits_oversized_single_file_without_deadlock() {
    let limit = 1024_u64;
    let oversized = limit * 4_u64;
    let budget = Arc::new(InFlightByteBudget::new(limit));

    // When `in_flight == 0`, an oversized file (> limit) must be admitted immediately.
    let permit = budget.acquire(oversized);
    assert_eq!(
        budget.current_in_flight(),
        oversized,
        "oversized file must be admitted when budget is empty"
    );

    // While the oversized file holds the budget, a second worker requesting even 1 byte must wait.
    let entered = Arc::new(AtomicBool::new(false));
    let entered_clone = Arc::clone(&entered);
    let budget_clone = Arc::clone(&budget);
    let waiter = thread::spawn(move || {
        let small = budget_clone.acquire(1_u64);
        entered_clone.store(true, Ordering::SeqCst);
        assert_eq!(
            budget_clone.current_in_flight(),
            1_u64,
            "second worker should observe only its own bytes once oversized permit drops"
        );
        drop(small);
    });

    thread::sleep(Duration::from_millis(25));
    assert!(
        !entered.load(Ordering::SeqCst),
        "second worker must stay blocked while oversized file exceeds budget"
    );

    // Dropping the oversized permit releases the budget and wakes the waiting worker.
    drop(permit);
    waiter.join().expect("waiting worker must finish cleanly");
    assert!(
        entered.load(Ordering::SeqCst),
        "waiting worker must acquire permit after oversized file drops"
    );
    assert_eq!(
        budget.current_in_flight(),
        0_u64,
        "in-flight bytes must return to 0 after all permits drop"
    );
}

#[test]
fn in_flight_byte_budget_bounds_concurrent_in_flight_bytes_across_workers() {
    let limit = 32_u64 * 1024_u64;
    let budget = Arc::new(InFlightByteBudget::new(limit));
    let worker_count = 8_usize;
    let file_sizes = [
        20_u64 * 1024_u64,
        18_u64 * 1024_u64,
        16_u64 * 1024_u64,
        14_u64 * 1024_u64,
        12_u64 * 1024_u64,
        10_u64 * 1024_u64,
        8_u64 * 1024_u64,
        6_u64 * 1024_u64,
    ];
    let active_bytes = Arc::new(AtomicU64::new(0_u64));
    let peak_bytes = Arc::new(AtomicU64::new(0_u64));
    let start_barrier = Arc::new(Barrier::new(worker_count));

    thread::scope(|scope| {
        for &size in &file_sizes {
            let budget_ref = Arc::clone(&budget);
            let active_ref = Arc::clone(&active_bytes);
            let peak_ref = Arc::clone(&peak_bytes);
            let barrier_ref = Arc::clone(&start_barrier);
            let _handle = scope.spawn(move || {
                let _leader = barrier_ref.wait();
                for _ in 0_usize..4_usize {
                    let permit = budget_ref.acquire(size);
                    let now = active_ref.fetch_add(size, Ordering::SeqCst) + size;
                    let _prev_peak = peak_ref.fetch_max(now, Ordering::SeqCst);
                    assert!(
                        now <= limit,
                        "concurrent in-flight bytes {now} exceeded budget limit {limit}"
                    );
                    thread::sleep(Duration::from_millis(2));
                    let _prev_active = active_ref.fetch_sub(size, Ordering::SeqCst);
                    drop(permit);
                }
            });
        }
    });

    assert!(
        peak_bytes.load(Ordering::SeqCst) <= limit,
        "observed peak in-flight bytes must stay within budget limit"
    );
    assert!(
        peak_bytes.load(Ordering::SeqCst) >= 20_u64 * 1024_u64,
        "workers must actually execute and record in-flight bytes"
    );
    assert_eq!(
        active_bytes.load(Ordering::SeqCst),
        0_u64,
        "active byte counter must return to zero"
    );
    assert_eq!(
        budget.current_in_flight(),
        0_u64,
        "budget must return to zero after all workers finish"
    );
    assert_eq!(
        MAX_INFLIGHT_BYTES,
        96_u64 * 1024_u64 * 1024_u64,
        "production default cap must be 96 MiB"
    );
}

#[test]
fn in_flight_byte_budget_releases_permit_on_unwind() {
    let budget = InFlightByteBudget::new(1024_u64);
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _permit = budget.acquire(4096_u64);
        panic!("simulated worker panic while holding permit");
    }));
    assert!(panicked.is_err(), "simulated panic must unwind");
    assert_eq!(
        budget.current_in_flight(),
        0_u64,
        "RAII Drop guard must release bytes even on panic unwind"
    );
    let next = budget.acquire(512_u64);
    assert_eq!(budget.current_in_flight(), 512_u64);
    drop(next);
    assert_eq!(budget.current_in_flight(), 0_u64);
}

#[test]
fn in_flight_byte_budget_blocks_new_small_acquisitions_while_oversized_waiter_is_queued() {
    let limit = 1024_u64;
    let oversized = limit * 2_u64;
    let budget = Arc::new(InFlightByteBudget::new(limit));

    // Hold a small initial permit so the oversized waiter must block.
    let initial = budget.acquire(256_u64);
    let oversized_entered = Arc::new(AtomicBool::new(false));
    let small_entered = Arc::new(AtomicBool::new(false));

    let b_over = Arc::clone(&budget);
    let over_flag = Arc::clone(&oversized_entered);
    let over_thread = thread::spawn(move || {
        let permit = b_over.acquire(oversized);
        assert_eq!(
            b_over.current_in_flight(),
            oversized,
            "oversized request must execute exclusively with zero overlapping small permits"
        );
        over_flag.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(25));
        drop(permit);
    });

    // Give the oversized waiter time to enqueue behind `initial`.
    thread::sleep(Duration::from_millis(20));
    assert!(!oversized_entered.load(Ordering::SeqCst));

    // A new small request arriving while an oversized waiter is queued must NOT jump ahead.
    let b_small = Arc::clone(&budget);
    let small_flag = Arc::clone(&small_entered);
    let small_thread = thread::spawn(move || {
        let permit = b_small.acquire(64_u64);
        small_flag.store(true, Ordering::SeqCst);
        drop(permit);
    });

    thread::sleep(Duration::from_millis(20));
    assert!(
        !small_entered.load(Ordering::SeqCst),
        "new small request must wait while oversized waiter is queued"
    );

    // Releasing `initial` admits the oversized file exclusively first, then the small file.
    drop(initial);
    over_thread.join().expect("oversized thread completes");
    small_thread.join().expect("small thread completes");
    assert!(oversized_entered.load(Ordering::SeqCst));
    assert!(small_entered.load(Ordering::SeqCst));
    assert_eq!(budget.current_in_flight(), 0_u64);
}

#[test]
fn streaming_merge_flush_preserves_unchanged_files_and_replaces_edited_file() {
    use super::cache::{self, CacheLimits, decode_table, encode_table, file_key};
    use super::fixtures::{self, MockSyntaxProvider};
    use super::interface::QueryUseCase as _;
    use super::types::{
        BatchBytes, BatchCache, BatchPath, ExecutionWorkers, ProfileRecording, QueryRequest,
        SourceFile,
    };
    use instrumentation::Off;
    use std::fs;

    let sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::default(),
        "demo-stream-merge",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let fp = sealed.fingerprint();
    let domain = sealed.domain();
    let temp = tempfile::tempdir().expect("tempdir");
    let runner = crate::factory::new_parallel(
        sealed,
        ExecutionWorkers::Single,
        BatchCache::Directory(temp.path().to_path_buf()),
        Off,
    );

    // 1. Cold run populates cache with two files.
    let cold = runner
        .query(QueryRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("a.demo")),
                    source: BatchBytes(b"fn alpha { 1 }".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("b.demo")),
                    source: BatchBytes(b"fn beta { 2 }".to_vec()),
                },
            ],
            recording: ProfileRecording::Off,
        })
        .expect("cold run");
    assert_eq!(cold.stats.files_executed, 2_usize);
    assert_eq!(cold.stats.files_from_cache, 0_usize);

    // 2. Mixed incremental run: a.demo replays from cache, b.demo is edited and stream-merged.
    let mixed = runner
        .query(QueryRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("a.demo")),
                    source: BatchBytes(b"fn alpha { 1 }".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("b.demo")),
                    source: BatchBytes(b"fn beta_edited { 3 }".to_vec()),
                },
            ],
            recording: ProfileRecording::Off,
        })
        .expect("mixed run");
    assert_eq!(mixed.stats.files_executed, 1_usize);
    assert_eq!(mixed.stats.files_from_cache, 1_usize);

    // Verify on-disk `.ryocache` matches canonical `encode_table` byte-for-byte.
    let cache_file = temp
        .path()
        .join(format!("{}.ryocache", cache::hex_digest(fp.as_bytes())));
    let raw = fs::read(&cache_file).expect("read merged cache file");
    let decoded = decode_table(&raw, fp, domain, CacheLimits::DEFAULT).expect("decode merged");
    assert_eq!(decoded.len(), 2_usize);
    assert!(decoded.contains_key(&file_key("a.demo", b"fn alpha { 1 }").expect("key a")));
    assert!(decoded.contains_key(&file_key("b.demo", b"fn beta_edited { 3 }").expect("key b")));
    let canonical = encode_table(&decoded, fp, CacheLimits::DEFAULT).expect("encode canonical");
    assert_eq!(
        raw, canonical,
        "streaming merge output must match canonical encode_table byte-for-byte"
    );

    // 3. Full warm replay hits both entries without executing either file.
    let warm = runner
        .query(QueryRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("a.demo")),
                    source: BatchBytes(b"fn alpha { 1 }".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("b.demo")),
                    source: BatchBytes(b"fn beta_edited { 3 }".to_vec()),
                },
            ],
            recording: ProfileRecording::Off,
        })
        .expect("warm run");
    assert_eq!(warm.stats.files_executed, 0_usize);
    assert_eq!(warm.stats.files_from_cache, 2_usize);
}

#[test]
fn screen_mode_diagnosed_parses_screened_files_and_isolates_warm_cache() {
    use super::fixtures::{self, MockSyntaxProvider};
    use super::interface::QueryUseCase as _;
    use super::types::{
        BatchBytes, BatchCache, BatchPath, ExecutionWorkers, ProfileRecording, QueryRequest,
        SourceFile,
    };
    use instrumentation::Off;
    use ryo_operators::direct_match::schema::ScreenMode;
    use std::sync::atomic::AtomicUsize;

    let temp = tempfile::tempdir().expect("temp cache dir");
    let cache_dir = BatchCache::Directory(temp.path().to_path_buf());
    let rule = r#"match i: ident where i.text = "needle_must_exist"; emit i;"#;
    let empty_rejected = vec![SourceFile {
        path: BatchPath(String::from("broken.demo")),
        source: BatchBytes(Vec::new()),
    }];

    // 1. Screened mode skips parsing when the literal screen rejects the file.
    let screened_opens = Arc::new(AtomicUsize::new(0_usize));
    let screened_sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::with_counter(Arc::clone(&screened_opens)),
        "demo-screen-mode",
        &[("r0", rule)],
        &[],
    );
    let screened_runner = crate::factory::new_configured(
        screened_sealed,
        ExecutionWorkers::Single,
        cache_dir.clone(),
        ScreenMode::Screened,
        Off,
    );
    let screened_report = screened_runner
        .query(QueryRequest {
            files: empty_rejected.clone(),
            recording: ProfileRecording::Off,
        })
        .expect("screened run");
    assert_eq!(screened_opens.load(Ordering::Relaxed), 0_usize);
    assert_eq!(screened_report.stats.files_rejected, 0_usize);

    // 2. Diagnosed mode uses an isolated cache fingerprint and always opens the parser.
    let diag_opens = Arc::new(AtomicUsize::new(0_usize));
    let diag_sealed = fixtures::compile_sealed_query(
        MockSyntaxProvider::with_counter(Arc::clone(&diag_opens)),
        "demo-screen-mode",
        &[("r0", rule)],
        &[],
    );
    let diag_runner = crate::factory::new_configured(
        diag_sealed,
        ExecutionWorkers::Single,
        cache_dir,
        ScreenMode::Diagnosed,
        Off,
    );
    let diag_cold = diag_runner
        .query(QueryRequest {
            files: empty_rejected.clone(),
            recording: ProfileRecording::Off,
        })
        .expect("diagnosed cold run");
    assert_eq!(diag_opens.load(Ordering::Relaxed), 1_usize);
    assert_eq!(diag_cold.stats.files_rejected, 1_usize);
    assert_eq!(diag_cold.rejected_files.len(), 1_usize);

    let diag_warm = diag_runner
        .query(QueryRequest {
            files: empty_rejected,
            recording: ProfileRecording::Off,
        })
        .expect("diagnosed warm run");
    assert_eq!(diag_opens.load(Ordering::Relaxed), 1_usize);
    assert_eq!(diag_warm.stats.files_from_cache, 1_usize);
    assert_eq!(diag_warm.stats.files_rejected, 1_usize);
}
