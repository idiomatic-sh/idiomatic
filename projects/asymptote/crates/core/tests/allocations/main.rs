//! Deterministic DHAT heap-allocation tests for `asymptote_core` hot paths.
//!
//! Each test executes in an isolated single-threaded subprocess with `dhat::Alloc` as the global allocator,
//! verifies zero retained heap leaks (`curr_bytes == 0`), and emits one structured `ASYMPTOTE_DHAT_BMF` line
//! carrying `total-blocks` and `max-bytes` for Asymptote's BMF memory-allocation gate.

#![cfg(test)]

/// Deterministic synthetic workload builders for the allocation suite.
mod fixtures;

use std::collections::BTreeMap;

use asymptote_core::domain::ratchet::types::Writing;
use asymptote_core::inbound::use_cases::check::interface::CheckUseCase as _;
use asymptote_core::outbound::lock::factory as lock_factory;
use asymptote_core::outbound::lock::interface::LockPort as _;
use asymptote_values::domain::judgement::types::{Failure, Status, Verdict};
use asymptote_values::domain::manifest::types::ProductRoot;

/// Counts every heap allocation inside this isolated allocation test process.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}

/// Keeps the active DHAT profiler alive and emits one deterministic BMF record when a test succeeds.
struct DhatGuard {
    /// Benchmark name emitted in the structured `ASYMPTOTE_DHAT_BMF` record.
    benchmark: &'static str,
    /// Active DHAT testing profiler kept alive for the lifetime of the guard.
    _profiler: dhat::Profiler,
}

impl Drop for DhatGuard {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let stats = dhat::HeapStats::get();
            let line = format!(
                "\nASYMPTOTE_DHAT_BMF\t{}\ttotal-blocks={}\tmax-bytes={}\n",
                self.benchmark, stats.total_blocks, stats.max_bytes,
            );
            std::io::Write::write_all(&mut std::io::stdout().lock(), line.as_bytes())
                .expect("write structured DHAT BMF line to stdout");
        }
    }
}

/// Starts an isolated DHAT testing profiler that reports deterministic `total-blocks` and `max-bytes`.
fn profile(benchmark: &'static str) -> DhatGuard {
    DhatGuard {
        benchmark,
        _profiler: dhat::Profiler::builder().testing().build(),
    }
}

/// Spawns an isolated single-threaded subprocess for one allocation test, or runs inline when already isolated.
fn isolated(name: &str) -> bool {
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
    if std::env::args().skip(1_usize).eq(exact) {
        return true;
    }
    let exe = std::env::current_exe().expect("locate current allocation test binary");
    let output = std::process::Command::new(exe)
        .args(exact)
        .output()
        .expect("spawn isolated allocation test subprocess");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success()
            && stdout
                .lines()
                .any(|line| line.starts_with("test result: ok. 1 passed;")),
        "isolated allocation test `{name}` failed:\n{stdout}\n{stderr}",
    );
    if std::env::args().any(|arg| arg == "--nocapture") {
        std::io::Write::write_all(&mut std::io::stdout().lock(), &output.stdout)
            .expect("forward isolated allocation test stdout");
    }
    false
}

/// Runs one unprofiled dry-run check and resets fake sinks so one-time lazy runtime or fake
/// initialization allocations on macOS occur before DHAT starts measuring per-check heap behavior.
fn warm_up(harness: &fixtures::AllocationHarness) {
    let _report = harness
        .check()
        .check(fixtures::check_request(Writing::DryRun))
        .expect("warmup check must succeed");
    harness.reset_sinks();
}

/// Measures SARIF 2.1.0 parsing (500 findings across 50 files), BLAKE3 line fingerprinting, and ratchet judgement.
#[test]
fn sarif_parse_and_judge() {
    if !isolated("sarif_parse_and_judge") {
        return;
    }
    let harness = fixtures::sarif::workload();
    warm_up(&harness);
    let request = fixtures::check_request(Writing::Write);

    let _guard = profile("sarif_parse_and_judge");
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .expect("SARIF workload check must succeed");
        assert_eq!(
            report.outcome.accepted.len(),
            400_usize,
            "400 findings should match accepted baseline",
        );
        assert_eq!(
            report.outcome.new.len(),
            100_usize,
            "100 findings should be reported as new",
        );
        assert_eq!(
            report.outcome.resolved.len(),
            20_usize,
            "20 baseline records should be resolved",
        );
        assert_eq!(
            report.verdict,
            Verdict::Changed,
            "unaccepted findings must produce Changed verdict",
        );
    }
    harness.reset_sinks();

    assert!(
        blocks() > before,
        "SARIF parse and judgement must allocate heap blocks",
    );
    assert_eq!(
        live_bytes(),
        0_usize,
        "SARIF parse and judgement must retain zero heap bytes after drop",
    );
}

/// Measures `JUnit` XML parsing across 20 testsuites and 200 test cases with 30 failures and 10 errors.
#[test]
fn junit_xml_parse() {
    if !isolated("junit_xml_parse") {
        return;
    }
    let harness = fixtures::junit::workload();
    warm_up(&harness);
    let request = fixtures::check_request(Writing::Write);

    let _guard = profile("junit_xml_parse");
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .expect("JUnit workload check must succeed");
        assert_eq!(
            report.verdict,
            Verdict::Undetermined,
            "failing JUnit run must produce Undetermined verdict",
        );
        let failure_count =
            report
                .runs
                .first()
                .map_or(0_usize, |tool_run| match &tool_run.run.status {
                    Status::Failed(Failure::TestsFailed { failures, .. }) => failures.len(),
                    Status::Completed | Status::Failed(_) => 0_usize,
                });
        assert_eq!(
            failure_count, 40_usize,
            "JUnit parser must extract all 30 failures and 10 errors",
        );
    }
    harness.reset_sinks();

    assert!(
        blocks() > before,
        "JUnit XML parse must allocate heap blocks",
    );
    assert_eq!(
        live_bytes(),
        0_usize,
        "JUnit XML parse must retain zero heap bytes after drop",
    );
}

/// Measures BMF JSON parsing and perf judgement across 100 measures (50 lower-is-better, 50 higher-is-better).
#[test]
fn bmf_parse_and_judge() {
    if !isolated("bmf_parse_and_judge") {
        return;
    }
    let harness = fixtures::bmf::workload();
    warm_up(&harness);
    let request = fixtures::check_request(Writing::DryRun);

    let _guard = profile("bmf_parse_and_judge");
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .expect("BMF workload check must succeed");
        assert_eq!(
            report.perf.held.0, 70_u32,
            "70 BMF measures should hold within tolerance",
        );
        assert_eq!(
            report.perf.improved.len(),
            15_usize,
            "15 BMF measures should improve across both directions",
        );
        assert_eq!(
            report.perf.regressed.len(),
            15_usize,
            "15 BMF measures should regress beyond tolerance",
        );
        assert!(
            report.perf.unseeded.is_empty(),
            "all 100 BMF measures should have seeded baselines",
        );
        assert_eq!(
            report.verdict,
            Verdict::Changed,
            "perf regressions must produce Changed verdict",
        );
    }
    harness.reset_sinks();

    assert!(
        blocks() > before,
        "BMF parse and judgement must allocate heap blocks",
    );
    assert_eq!(
        live_bytes(),
        0_usize,
        "BMF parse and judgement must retain zero heap bytes after drop",
    );
}

/// Measures parsing, BLAKE3 verification, DAG folding, and reconciliation of 50 TOML lock operation files.
#[test]
fn lock_fold_and_reconcile() {
    if !isolated("lock_fold_and_reconcile") {
        return;
    }
    let fixture = fixtures::lock_fold::workload();
    assert_eq!(
        fixture.raw_operations().len(),
        50_usize,
        "setup must prepare exactly 50 serialized operation files",
    );
    let verifier = lock_factory::toml(ProductRoot(fixtures::PRODUCT_ROOT.into()));
    if let Some((id, text)) = fixture.raw_operations().iter().next() {
        let _parsed = verifier
            .parse(id, text)
            .expect("warmup serialized lock operation must parse and verify");
    }
    warm_up(fixture.harness());
    assert!(
        fixture.harness().lock().held().is_empty(),
        "warmup dry-run must leave LockFake empty before profiled lock fold",
    );
    let request = fixtures::check_request(Writing::Write);

    let _guard = profile("lock_fold_and_reconcile");
    let before = blocks();
    {
        let mut parsed = BTreeMap::new();
        for (id, text) in fixture.raw_operations() {
            let operation = verifier
                .parse(id, text)
                .expect("every serialized lock operation must parse and verify");
            drop(parsed.insert(id.clone(), operation));
        }
        *fixture
            .harness()
            .lock()
            .operations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = parsed;

        let report = fixture
            .harness()
            .check()
            .check(request)
            .expect("lock fold check must succeed");
        assert_eq!(
            report.outcome.accepted.len(),
            84_usize,
            "folded 50-operation lock should accept 84 standing findings",
        );
        assert_eq!(
            report.outcome.new.len(),
            6_usize,
            "six removed records still present in SARIF should surface as new",
        );
        assert_eq!(
            report.outcome.resolved.len(),
            8_usize,
            "eight absent baseline findings should surface as resolved",
        );
    }
    fixture.harness().reset_sinks();
    *fixture
        .harness()
        .lock()
        .operations
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = BTreeMap::new();

    assert!(
        blocks() > before,
        "lock fold and reconciliation must allocate heap blocks",
    );
    assert_eq!(
        live_bytes(),
        0_usize,
        "lock fold and reconciliation must retain zero heap bytes after drop",
    );
}
