//! Deterministic DHAT heap-allocation benchmarks for `asymptote_core` hot paths.
//!
//! Each workload executes in an isolated single-threaded subprocess with `dhat::Alloc` as the global allocator,
//! verifies zero retained heap leaks (`curr_bytes == 0`), and emits pure Asymptote Bencher Metric Format (BMF)
//! JSON carrying `max-bytes`, `total-blocks`, and `total-bytes` directly to stdout under `--bench`.

/// Deterministic synthetic workload builders for the allocation benchmark suite.
mod fixtures;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::process::{Command, ExitCode};

use asymptote_core::domain::ratchet::types::Writing;
use asymptote_core::inbound::use_cases::check::interface::CheckUseCase as _;
use asymptote_core::outbound::lock::factory as lock_factory;
use asymptote_core::outbound::lock::interface::LockPort as _;
use asymptote_values::domain::judgement::types::{Failure, Status, Verdict};
use asymptote_values::domain::manifest::types::ProductRoot;

/// Counts every heap allocation inside this isolated allocation benchmark process.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// CLI flag selecting one isolated child workload.
const CHILD_FLAG: &str = "--run-case";

/// Structured marker emitted by each isolated child process and parsed by the parent runner.
const MARKER: &str = "ASYMPTOTE_DHAT_BMF";

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}

/// Emits one deterministic structured DHAT BMF record to stdout after profiling finishes.
fn emit_record(benchmark: &str, stats: &dhat::HeapStats) -> Result<(), String> {
    let line = format!(
        "\n{MARKER}\t{benchmark}\tmax-bytes={}\ttotal-blocks={}\ttotal-bytes={}\n",
        stats.max_bytes, stats.total_blocks, stats.total_bytes,
    );
    std::io::stdout()
        .lock()
        .write_all(line.as_bytes())
        .map_err(|error| format!("write structured DHAT BMF line: {error}"))
}

/// Runs one unprofiled dry-run check and resets fake sinks before DHAT profiling starts.
fn warm_up(harness: &fixtures::AllocationHarness) -> Result<(), String> {
    let _report = harness
        .check()
        .check(fixtures::check_request(Writing::DryRun))
        .map_err(|error| format!("warmup check failed: {error}"))?;
    harness.reset_sinks();
    Ok(())
}

/// Measures SARIF 2.1.0 parsing (500 findings across 50 files), BLAKE3 line fingerprinting, and ratchet judgement.
fn sarif_parse_and_judge() -> Result<(), String> {
    let harness = fixtures::sarif::workload()?;
    warm_up(&harness)?;
    let request = fixtures::check_request(Writing::Write);

    let profiler = dhat::Profiler::builder().testing().build();
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .map_err(|error| format!("SARIF workload check failed: {error}"))?;
        assert_eq!(report.outcome.accepted.len(), 400_usize, "400 accepted");
        assert_eq!(report.outcome.new.len(), 100_usize, "100 new");
        assert_eq!(report.outcome.resolved.len(), 20_usize, "20 resolved");
        assert_eq!(report.verdict, Verdict::Changed, "Changed verdict");
    }
    harness.reset_sinks();

    let stats = dhat::HeapStats::get();
    assert!(blocks() > before, "SARIF check must allocate heap blocks");
    assert_eq!(live_bytes(), 0_usize, "SARIF check must retain zero bytes");
    drop(profiler);
    emit_record("sarif_parse_and_judge", &stats)
}

/// Measures `JUnit` XML parsing across 20 testsuites and 200 test cases with 30 failures and 10 errors.
fn junit_xml_parse() -> Result<(), String> {
    let harness = fixtures::junit::workload()?;
    warm_up(&harness)?;
    let request = fixtures::check_request(Writing::Write);

    let profiler = dhat::Profiler::builder().testing().build();
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .map_err(|error| format!("JUnit workload check failed: {error}"))?;
        assert_eq!(report.verdict, Verdict::Undetermined, "Undetermined");
        let failure_count =
            report
                .runs
                .first()
                .map_or(0_usize, |tool_run| match &tool_run.run.status {
                    Status::Failed(Failure::TestsFailed { failures, .. }) => failures.len(),
                    Status::Completed | Status::Failed(_) => 0_usize,
                });
        assert_eq!(failure_count, 40_usize, "30 failures + 10 errors");
    }
    harness.reset_sinks();

    let stats = dhat::HeapStats::get();
    assert!(blocks() > before, "JUnit parse must allocate heap blocks");
    assert_eq!(live_bytes(), 0_usize, "JUnit parse must retain zero bytes");
    drop(profiler);
    emit_record("junit_xml_parse", &stats)
}

/// Measures BMF JSON parsing and perf judgement across 100 measures (50 lower-is-better, 50 higher-is-better).
fn bmf_parse_and_judge() -> Result<(), String> {
    let harness = fixtures::bmf::workload()?;
    warm_up(&harness)?;
    let request = fixtures::check_request(Writing::DryRun);

    let profiler = dhat::Profiler::builder().testing().build();
    let before = blocks();
    {
        let report = harness
            .check()
            .check(request)
            .map_err(|error| format!("BMF workload check failed: {error}"))?;
        assert_eq!(report.perf.held.0, 70_u32, "70 held");
        assert_eq!(report.perf.improved.len(), 15_usize, "15 improved");
        assert_eq!(report.perf.regressed.len(), 15_usize, "15 regressed");
        assert_eq!(report.perf.unseeded.len(), 0_usize, "0 unseeded");
        assert_eq!(report.verdict, Verdict::Changed, "Changed verdict");
    }
    harness.reset_sinks();

    let stats = dhat::HeapStats::get();
    assert!(blocks() > before, "BMF check must allocate heap blocks");
    assert_eq!(live_bytes(), 0_usize, "BMF check must retain zero bytes");
    drop(profiler);
    emit_record("bmf_parse_and_judge", &stats)
}

/// Measures parsing, BLAKE3 verification, DAG folding, and reconciliation of 50 TOML lock operation files.
fn lock_fold_and_reconcile() -> Result<(), String> {
    let fixture = fixtures::lock_fold::workload()?;
    assert_eq!(fixture.raw_operations().len(), 50_usize, "50 operations");
    let verifier = lock_factory::toml(ProductRoot(fixtures::PRODUCT_ROOT.into()));
    if let Some((id, text)) = fixture.raw_operations().iter().next() {
        let _parsed = verifier
            .parse(id, text)
            .map_err(|error| format!("warmup parse failed: {error}"))?;
    }
    warm_up(fixture.harness())?;
    assert_eq!(fixture.harness().lock().held().len(), 0_usize, "empty lock");
    let request = fixtures::check_request(Writing::Write);

    let profiler = dhat::Profiler::builder().testing().build();
    let before = blocks();
    {
        let mut parsed = BTreeMap::new();
        for (id, text) in fixture.raw_operations() {
            let operation = verifier
                .parse(id, text)
                .map_err(|error| format!("lock operation parse failed: {error}"))?;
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
            .map_err(|error| format!("lock fold check failed: {error}"))?;
        assert_eq!(report.outcome.accepted.len(), 84_usize, "84 accepted");
        assert_eq!(report.outcome.new.len(), 6_usize, "6 new");
        assert_eq!(report.outcome.resolved.len(), 8_usize, "8 resolved");
    }
    fixture.harness().reset_sinks();
    *fixture
        .harness()
        .lock()
        .operations
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = BTreeMap::new();

    let stats = dhat::HeapStats::get();
    assert!(blocks() > before, "lock fold must allocate heap blocks");
    assert_eq!(live_bytes(), 0_usize, "lock fold must retain zero bytes");
    drop(profiler);
    emit_record("lock_fold_and_reconcile", &stats)
}

/// One named isolated allocation workload entry point.
type WorkloadEntry = (&'static str, fn() -> Result<(), String>);

/// Ordered registry of all isolated allocation workloads.
const WORKLOADS: &[WorkloadEntry] = &[
    ("bmf_parse_and_judge", bmf_parse_and_judge),
    ("junit_xml_parse", junit_xml_parse),
    ("lock_fold_and_reconcile", lock_fold_and_reconcile),
    ("sarif_parse_and_judge", sarif_parse_and_judge),
];

/// Parse one isolated child process's `ASYMPTOTE_DHAT_BMF` record into a BMF JSON map.
fn parse_child_record(
    expected_name: &str,
    stdout: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let mut found = None;
    for raw_line in stdout.lines() {
        let line = raw_line.trim_end_matches('\r');
        let Some(rest) = line.strip_prefix(MARKER) else {
            continue;
        };
        let Some(payload) = rest.strip_prefix('\t') else {
            return Err(format!("malformed {MARKER} record for `{expected_name}`"));
        };
        let mut fields = payload.split('\t');
        let name = fields.next().unwrap_or("");
        if name != expected_name {
            return Err(format!(
                "unexpected benchmark `{name}` in isolated child `{expected_name}`"
            ));
        }
        let mut metrics = serde_json::Map::new();
        for field in fields {
            let (key, value) = field
                .split_once('=')
                .ok_or_else(|| format!("malformed counter `{field}` in `{expected_name}`"))?;
            if !matches!(key, "max-bytes" | "total-blocks" | "total-bytes") {
                return Err(format!("unknown counter `{key}` in `{expected_name}`"));
            }
            let parsed = value.parse::<u64>().map_err(|error| {
                format!("invalid integer `{value}` for `{expected_name}/{key}`: {error}")
            })?;
            if metrics
                .insert(key.to_owned(), serde_json::json!({ "value": parsed }))
                .is_some()
            {
                return Err(format!("duplicate counter `{expected_name}/{key}`"));
            }
        }
        if metrics.len() != 3_usize {
            return Err(format!(
                "incomplete DHAT counters for `{expected_name}`: expected max-bytes, total-blocks, total-bytes"
            ));
        }
        if found.replace(metrics).is_some() {
            return Err(format!("duplicate {MARKER} record for `{expected_name}`"));
        }
    }
    found.ok_or_else(|| format!("missing {MARKER} record for `{expected_name}`"))
}

/// Run all workloads in isolated single-threaded subprocesses and emit pure BMF JSON under `--bench`.
fn run_parent(emit_bmf: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| format!("locate bench binary: {error}"))?;
    let mut doc = serde_json::Map::new();
    for &(name, _) in WORKLOADS {
        let output = Command::new(&exe)
            .args([CHILD_FLAG, name])
            .output()
            .map_err(|error| format!("spawn isolated workload `{name}`: {error}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            return Err(format!(
                "isolated allocation workload `{name}` failed ({}):\n{stdout}\n{stderr}",
                output.status
            ));
        }
        let metrics = parse_child_record(name, &stdout)?;
        if doc
            .insert(name.to_owned(), serde_json::Value::Object(metrics))
            .is_some()
        {
            return Err(format!("duplicate benchmark `{name}`"));
        }
    }
    if emit_bmf {
        let formatted = serde_json::to_string_pretty(&serde_json::Value::Object(doc))
            .map_err(|error| format!("format BMF JSON: {error}"))?;
        writeln!(std::io::stdout().lock(), "{formatted}")
            .map_err(|error| format!("write BMF JSON: {error}"))?;
    } else {
        writeln!(
            std::io::stderr().lock(),
            "allocations: {} workloads verified with 0 leaks",
            WORKLOADS.len()
        )
        .map_err(|error| format!("write summary: {error}"))?;
    }
    Ok(())
}

/// Execute either one isolated workload (`--run-case <name>`) or the full parent suite.
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1_usize).collect();
    if let Some(pos) = args.iter().position(|arg| arg == CHILD_FLAG) {
        let target = args
            .get(pos + 1_usize)
            .ok_or_else(|| format!("missing workload name after `{CHILD_FLAG}`"))?;
        let workload = WORKLOADS
            .iter()
            .find_map(|&(name, func)| (name == target.as_str()).then_some(func))
            .ok_or_else(|| format!("unknown allocation workload `{target}`"))?;
        workload()
    } else {
        let emit_bmf = args.iter().any(|arg| arg == "--bench");
        run_parent(emit_bmf)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            drop(writeln!(std::io::stderr().lock(), "{error}"));
            ExitCode::FAILURE
        }
    }
}
