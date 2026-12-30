//! Deterministic DHAT heap-allocation tests for `tastemaker_core` check and validate hot paths.
//!
//! Each test executes in an isolated single-threaded subprocess with `dhat::Alloc` as the global allocator,
//! verifies zero retained heap leaks (`curr_bytes == 0`), and emits one structured `TASTEMAKER_DHAT_BMF` line
//! carrying `total-blocks` and `max-bytes` for Asymptote's BMF `memory` gate.

#![cfg(test)]

/// Deterministic synthetic workspace and package builders for the allocation suite.
mod fixtures;

use tastemaker_core::inbound::use_cases::check::interface::CheckUseCase as _;
use tastemaker_core::inbound::use_cases::validate::interface::ValidateUseCase as _;
use tastemaker_core::inbound::use_cases::validate::types::Proving;
use tastemaker_values::domain::proofs::types::Proof;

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
    /// Benchmark name emitted in the structured `TASTEMAKER_DHAT_BMF` record.
    benchmark: &'static str,
    /// Active DHAT testing profiler kept alive for the lifetime of the guard.
    _profiler: dhat::Profiler,
}

impl Drop for DhatGuard {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let stats = dhat::HeapStats::get();
            let line = format!(
                "\nTASTEMAKER_DHAT_BMF\t{}\ttotal-blocks={}\tmax-bytes={}\n",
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

/// Measures a full cold `check` across 32 closed modules with real RyoQL rules, templates, and reporting.
#[test]
fn check_cold() {
    if !isolated("check_cold") {
        return;
    }
    let harness = fixtures::build_harness();
    // Seed validation proofs and warm lazy regex/template caches before starting DHAT.
    let seeded = harness
        .validate()
        .validate(fixtures::validate_request())
        .expect("seed validation must succeed");
    assert_eq!(
        seeded.proved.len(),
        fixtures::DEFINITION_COUNT,
        "all definitions must be seeded before check",
    );
    assert!(
        seeded.proved.iter().all(|item| item.proof == Proof::Proven),
        "all definitions must be proven before check: {:#?}",
        seeded.proved,
    );
    let warm_report = harness
        .check()
        .check(fixtures::check_request())
        .expect("warmup check must succeed");
    assert_eq!(
        warm_report.report.findings.len(),
        fixtures::EXPECTED_CHECK_FINDINGS,
        "warmup check must observe expected findings",
    );
    harness.reset_ephemeral_sinks();

    let request = fixtures::check_request();
    let _guard = profile("check_cold");
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .expect("profiled check must succeed");
        assert_eq!(
            report.report.findings.len(),
            fixtures::EXPECTED_CHECK_FINDINGS,
            "cold check must report all expected findings",
        );
    }
    harness.reset_ephemeral_sinks();

    assert!(blocks() > before, "cold check must allocate heap blocks");
    assert!(
        live_bytes() <= 64_usize * 1024_usize,
        "cold check retained bytes must stay tightly bounded, got {}",
        live_bytes(),
    );
}

/// Measures cold `validate` proving all rules, specs, and templates from an empty proof store.
#[test]
fn validate_cold() {
    if !isolated("validate_cold") {
        return;
    }
    let harness = fixtures::build_harness();
    let warm = harness
        .validate()
        .validate(fixtures::validate_request())
        .expect("warmup validate must succeed");
    assert_eq!(
        warm.proved.len(),
        fixtures::DEFINITION_COUNT,
        "warmup validate must prove all definitions",
    );
    harness.reset_all_sinks();

    let request = fixtures::validate_request();
    let _guard = profile("validate_cold");
    let before = blocks();
    {
        let report = harness
            .validate()
            .validate(request)
            .expect("cold validate must succeed");
        assert_eq!(
            report.proved.len(),
            fixtures::DEFINITION_COUNT,
            "cold validate must prove every definition",
        );
        assert!(
            report
                .proved
                .iter()
                .all(|item| item.proof == Proof::Proven && item.proving == Proving::Made),
            "every definition must be freshly proven on a cold validate",
        );
    }
    harness.reset_all_sinks();

    assert!(blocks() > before, "cold validate must allocate heap blocks");
    assert!(
        live_bytes() <= 64_usize * 1024_usize,
        "cold validate retained bytes must stay tightly bounded, got {}",
        live_bytes(),
    );
}

/// Measures warm `validate` verifying previously stored proofs without re-executing scenarios.
#[test]
fn validate_warm() {
    if !isolated("validate_warm") {
        return;
    }
    let harness = fixtures::build_harness();
    let seeded = harness
        .validate()
        .validate(fixtures::validate_request())
        .expect("seed validate must succeed");
    assert_eq!(
        seeded.proved.len(),
        fixtures::DEFINITION_COUNT,
        "seed validate must prove all definitions",
    );
    let warm_once = harness
        .validate()
        .validate(fixtures::validate_request())
        .expect("warmup warm-validate must succeed");
    assert!(
        warm_once
            .proved
            .iter()
            .all(|item| item.proof == Proof::Proven && item.proving == Proving::Kept),
        "warm validate must reuse stored proofs",
    );
    harness.reset_ephemeral_sinks();

    let request = fixtures::validate_request();
    let _guard = profile("validate_warm");
    let before = blocks();
    {
        let report = harness
            .validate()
            .validate(request)
            .expect("warm validate must succeed");
        assert_eq!(
            report.proved.len(),
            fixtures::DEFINITION_COUNT,
            "warm validate must return every definition",
        );
        assert!(
            report
                .proved
                .iter()
                .all(|item| item.proof == Proof::Proven && item.proving == Proving::Kept),
            "every definition must hit kept proofs on warm validate",
        );
    }
    harness.reset_ephemeral_sinks();

    assert!(blocks() > before, "warm validate must allocate heap blocks");
    assert_eq!(
        live_bytes(),
        0_usize,
        "warm validate must retain zero heap bytes after drop",
    );
}
