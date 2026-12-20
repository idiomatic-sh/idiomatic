//! DHAT heap-allocation scaling (N vs 4N), zero retained heap leak, and bounded `SessionCache`
//! retention proofs for `ryo_query`.

use dhat::{Alloc, HeapStats, Profiler};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use programs_load::IntegrationProgramsLoad;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, EmptyHeadings, QueryConfig, QueryHeadingsSelection,
    RefusalSelection, SchedulerSelection, UnspannedRefusal,
};

#[path = "../support/allocations/fake.rs"]
mod allocations;
#[path = "../support/catalog/factory.rs"]
mod catalog;
#[path = "../support/cross_file_parts/factory.rs"]
mod cross_file_parts;
#[path = "../support/integration/fake.rs"]
mod integration;
#[path = "../support/language/fake.rs"]
mod language;
#[path = "../support/plan/factory.rs"]
mod plan;
#[path = "../support/programs_load/fake.rs"]
mod programs_load;
#[path = "../support/snapshots/factory.rs"]
mod snapshots;
#[path = "../support/tables/fake.rs"]
mod tables;
#[path = "../support/visit/factory.rs"]
mod visit;

#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

/// Zero-cost measurement kit for DHAT allocation proofs.
#[derive(Clone, Copy, Default)]
struct AllocOff;

impl Instruments for AllocOff {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Measured heap delta across one owned query batch.
struct BatchDelta {
    bytes: u64,
    blocks: u64,
    before_bytes: usize,
    after_bytes: usize,
    before_blocks: usize,
    after_blocks: usize,
}

/// Measures `use_case.query` heap allocations for a single pre-built `request` with NO
/// `request.clone()` inside the measured DHAT window.
fn measure_owned_request(
    use_case: &impl QueryUseCase,
    request: BatchQueryRequest,
    expected_rows: usize,
) -> Result<BatchDelta, String> {
    let before = HeapStats::get();
    let result = use_case.query(request);
    let Ok(report) = result else {
        return Err("allocation query must succeed".to_owned());
    };
    assert_eq!(
        report.rows.len(),
        expected_rows,
        "query must emit expected rows"
    );
    drop(report);
    let after = HeapStats::get();
    Ok(BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    })
}

/// Measures retained live heap delta across constructing, running, and dropping `requests`
/// so `after_bytes - before_bytes` measures exact net heap retained by `use_case`.
fn measure_retained_delta(
    use_case: &impl QueryUseCase,
    make_requests: impl FnOnce() -> Result<Vec<BatchQueryRequest>, String>,
) -> Result<BatchDelta, String> {
    let before = HeapStats::get();
    for request in make_requests()? {
        let result = use_case.query(request);
        let Ok(report) = result else {
            return Err("allocation query must succeed".to_owned());
        };
        assert!(
            !report.rows.is_empty(),
            "query must emit at least one row per file"
        );
        drop(report);
    }
    let after = HeapStats::get();
    Ok(BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    })
}

/// Verifies zero-leak warm execution and bounded `SessionCache` eviction past 64 scopes.
fn assert_zero_leak_and_bounded_session_cache<U>(use_case: &U) -> Result<(), String>
where
    U: QueryUseCase,
{
    let zero_leak = measure_retained_delta(use_case, || {
        std::iter::repeat_with(|| allocations::scaling_request("files_scale", 1_usize, 8_usize))
            .take(8_usize)
            .collect()
    })?;
    assert_eq!(
        zero_leak.after_bytes, zero_leak.before_bytes,
        "warmed query must retain zero live heap bytes"
    );
    assert_eq!(
        zero_leak.after_blocks, zero_leak.before_blocks,
        "warmed query must retain zero live heap blocks"
    );

    let fill = measure_retained_delta(use_case, || {
        (0_usize..64_usize)
            .map(|idx| allocations::scaling_request(&format!("scope_{idx:03}"), 1_usize, 1_usize))
            .collect()
    })?;
    assert!(
        fill.after_bytes > fill.before_bytes,
        "populating 64 distinct SessionCache scopes must genuinely retain cache bytes: before={}, after={}",
        fill.before_bytes,
        fill.after_bytes
    );
    let overflow = measure_retained_delta(use_case, || {
        (64_usize..96_usize)
            .map(|idx| allocations::scaling_request(&format!("scope_{idx:03}"), 1_usize, 1_usize))
            .collect()
    })?;
    assert_eq!(
        overflow.after_bytes, overflow.before_bytes,
        "SessionCache eviction past SESSION_CACHE (64) must retain zero extra bytes"
    );
    assert_eq!(
        overflow.after_blocks, overflow.before_blocks,
        "SessionCache eviction past SESSION_CACHE (64) must retain zero extra blocks"
    );
    Ok(())
}

/// At 16 files the SDK used 1,029,447 bytes on Windows and 445,551 on macOS.
/// Both Linux bases used under 1,200 blocks. Bound startup independently of growth.
fn assert_base_budget(base: &BatchDelta) {
    assert!(base.bytes <= 1_200_000, "base used {} bytes", base.bytes);
    assert!(base.blocks <= 2_048, "base used {} blocks", base.blocks);
}

#[test]
fn query_allocations_scale_linearly_n_vs_4n_and_session_cache_stays_bounded() -> Result<(), String>
{
    let _profiler = Profiler::builder().testing().build();

    let config = QueryConfig {
        cache: CacheSelection::Discard,
        scheduler: SchedulerSelection::Sequential,
        ..QueryConfig::default()
    };
    let (use_case, _scans) = integration::build_scripted_use_case(
        IntegrationProgramsLoad::new(),
        false,
        integration::byte_length_answer,
        config,
        RefusalSelection::from(UnspannedRefusal),
        QueryHeadingsSelection::from(EmptyHeadings),
        AllocOff,
    );

    let _warm_files = measure_owned_request(
        &use_case,
        allocations::scaling_request("files_scale", 1_usize, 1_usize)?,
        1_usize,
    )?;
    let _warm_r1 = measure_owned_request(
        &use_case,
        allocations::scaling_request("rules_one", 1_usize, 1_usize)?,
        1_usize,
    )?;
    let _warm_r4 = measure_owned_request(
        &use_case,
        allocations::scaling_request("rules_four", 4_usize, 1_usize)?,
        4_usize,
    )?;

    let base_files = measure_owned_request(
        &use_case,
        allocations::scaling_request("files_scale", 1, 16)?,
        16,
    )?;
    let req_64_files = allocations::scaling_request("files_scale", 1_usize, 64_usize)?;
    let req_256_files = allocations::scaling_request("files_scale", 1_usize, 256_usize)?;
    let small_files = measure_owned_request(&use_case, req_64_files, 64_usize)?;
    let quad_files = measure_owned_request(&use_case, req_256_files, 256_usize)?;

    assert_base_budget(&base_files);
    // Successive increments (16 to 64, 64 to 256) add four times as many files.
    // Subtracting adjacent readings cancels fixed per-request platform costs.
    for (unit, base, small, quad) in [
        (
            "bytes",
            base_files.bytes,
            small_files.bytes,
            quad_files.bytes,
        ),
        (
            "blocks",
            base_files.blocks,
            small_files.blocks,
            quad_files.blocks,
        ),
    ] {
        assert!(
            base > 0 && small > base && quad > small,
            "expected increasing {unit}: {base}, {small}, {quad}"
        );
        let first = small - base;
        let second = quad - small;
        assert!(
            (2 * first..=9 * first / 2).contains(&second),
            "file-count {unit} increments scaled outside 2x..=4.5x: {base}, {small}, {quad}"
        );
        assert!(
            quad * 2 <= small * 9,
            "total {unit} grew superlinearly: {small}, {quad}"
        );
        #[cfg(target_os = "linux")]
        assert!(
            quad >= small * 2,
            "Linux total {unit} scaled sublinearly: {small}, {quad}"
        );
    }

    let req_1_rule = allocations::scaling_request("rules_one", 1_usize, 16_usize)?;
    let req_4_rules = allocations::scaling_request("rules_four", 4_usize, 16_usize)?;
    let small_rules = measure_owned_request(&use_case, req_1_rule, 16_usize)?;
    let quad_rules = measure_owned_request(&use_case, req_4_rules, 64_usize)?;

    assert!(
        quad_rules.bytes > small_rules.bytes,
        "4 rules must allocate more bytes than 1 rule: 1={}, 4={}",
        small_rules.bytes,
        quad_rules.bytes
    );
    assert!(
        quad_rules.bytes * 2_u64 <= small_rules.bytes * 9_u64,
        "rule-count bytes grew superlinearly: 1={}, 4={}",
        small_rules.bytes,
        quad_rules.bytes
    );
    assert!(
        quad_rules.blocks * 2_u64 <= small_rules.blocks * 9_u64,
        "rule-count blocks grew superlinearly: 1={}, 4={}",
        small_rules.blocks,
        quad_rules.blocks
    );

    assert_zero_leak_and_bounded_session_cache(&use_case)?;
    Ok(())
}
