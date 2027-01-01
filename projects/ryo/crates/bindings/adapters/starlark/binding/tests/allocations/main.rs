//! Dedicated heap allocation budget runner for `idiomatic-sh-ryo-binding-starlark-runtime`.
#![cfg(test)]

use self::allocations_support::{DropStatsProbe, ESTIMATE_ARGS_POINT};
use core::sync::atomic::Ordering;
use dhat::{Alloc, HeapStats, Profiler};
use ryo_bindings::binding::errors::BindingError;
use std::hint;
use std::io::Result as IoResult;
use std::thread::{self, Builder, ThreadId};

/// Global heap profiler allocator for deterministic allocation checks.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "../support/allocations/factory.rs"]
mod allocations_support;

/// Verify that refusing an empty Starlark load request performs zero heap allocations.
fn measure_empty_refusal() {
    let profiler = Profiler::builder().testing().build();
    let loader = allocations_support::new_loader();
    let before = HeapStats::get();
    let outcome = hint::black_box(allocations_support::run_empty_refusal(&loader));
    let live = HeapStats::get();
    allocations_support::assert_empty_refusal(&outcome);
    let after = HeapStats::get();
    drop(loader);
    drop(profiler);
    assert_eq!(
        live.total_blocks.saturating_sub(before.total_blocks),
        0_u64,
        "empty load request refusal must allocate zero heap blocks"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "empty load request refusal must retain zero live heap bytes"
    );
}

/// Closed selector-graph topology measured under isolated `StepSlot::drop`.
#[derive(Clone, Copy)]
enum DropWorkload {
    /// Deep linear `StepHandle` chain (`300` chained steps).
    Linear,
    /// Deep binary-branching + shared-tail `StepHandle` graph.
    Branching,
    /// Deep `WithFields` `StepHandle` chain (`150` payload steps).
    WithFields,
}

/// Isolated `StepSlot::drop` and `drop(rules)` heap statistics returned by [`run_isolated_step_drop`].
struct IsolatedDropReport {
    /// Count of isolated `drop_module` observations recorded during the measured run.
    observed: usize,
    /// Heap blocks allocated strictly between `enter(drop_module)` and `leave(drop_module)`.
    module_drop_blocks: u64,
    /// Live heap bytes immediately before `drop(module)`.
    before_drop_bytes: usize,
    /// Live heap bytes immediately after `drop(module)`.
    after_drop_bytes: usize,
    /// Heap blocks allocated strictly around `drop(rules)`.
    rules_drop_blocks: u64,
    /// Live heap bytes immediately before the measured `load`.
    pre_load_curr_bytes: usize,
    /// Live heap bytes immediately after `drop(rules)`.
    post_rules_curr_bytes: usize,
    /// Thread id of the 256 KiB stack worker thread.
    worker_thread: ThreadId,
    /// Thread id observed inside `drop(module)` (must equal `worker_thread`).
    drop_thread: Option<ThreadId>,
}

/// Execute `workload` on a 256 KiB stack with isolated `drop(module)` and `drop(rules)` snapshots.
fn run_isolated_step_drop(workload: DropWorkload) -> IsolatedDropReport {
    let probe = DropStatsProbe::new();
    let loader = allocations_support::new_probed_loader(probe.clone());
    let run_once = || match workload {
        DropWorkload::Linear => allocations_support::run_linear_chain_load(&loader),
        DropWorkload::Branching => allocations_support::run_branching_chain_load(&loader),
        DropWorkload::WithFields => allocations_support::run_with_fields_chain_load(&loader),
    };
    let run_on_small_stack = || {
        thread::scope(|scope| {
            let handle = Builder::new()
                .stack_size(256_usize * 1024_usize)
                .spawn_scoped(scope, || {
                    let tid = thread::current().id();
                    let rules = run_once().expect("workload must load cleanly on 256 KiB stack");
                    assert_eq!(rules.0.len(), 1_usize, "expected one loaded rule");
                    let pre_rules_drop = HeapStats::get();
                    drop(rules);
                    let post_rules_drop = HeapStats::get();
                    (tid, pre_rules_drop, post_rules_drop)
                })
                .expect("spawn 256 KiB stack worker");
            handle
                .join()
                .expect("iterative drop must not overflow a 256 KiB stack")
        })
    };
    let (warmup_tid, ..) = run_on_small_stack();
    assert_ne!(
        warmup_tid,
        thread::current().id(),
        "warmup must execute on the spawned 256 KiB stack thread"
    );
    probe.reset();
    let pre_load = HeapStats::get();
    let (worker_thread, pre_rules_drop, post_rules_drop) = run_on_small_stack();
    let post_load = HeapStats::get();
    let drop_thread = probe.slot.drop_thread.lock().ok().and_then(|guard| *guard);
    let report = IsolatedDropReport {
        observed: probe.slot.observed.load(Ordering::Relaxed),
        module_drop_blocks: probe.slot.drop_blocks.load(Ordering::Relaxed),
        before_drop_bytes: probe.slot.before_bytes.load(Ordering::Relaxed),
        after_drop_bytes: probe.slot.after_bytes.load(Ordering::Relaxed),
        rules_drop_blocks: post_rules_drop
            .total_blocks
            .saturating_sub(pre_rules_drop.total_blocks),
        pre_load_curr_bytes: pre_load.curr_bytes,
        post_rules_curr_bytes: post_load.curr_bytes,
        worker_thread,
        drop_thread,
    };
    drop(loader);
    drop(probe);
    assert_eq!(
        report.drop_thread,
        Some(report.worker_thread),
        "StepSlot::drop during drop(module) must run directly on the 256 KiB stack thread"
    );
    assert_eq!(
        report.rules_drop_blocks, 0_u64,
        "isolated drop(rules) must allocate zero heap blocks"
    );
    assert_eq!(
        report.post_rules_curr_bytes, report.pre_load_curr_bytes,
        "load + drop must retain zero live heap bytes"
    );
    report
}

/// Verify isolated zero-allocation `StepSlot::drop` on a deep linear chain.
fn measure_linear_step_drop() {
    let profiler = Profiler::builder().testing().build();
    let report = run_isolated_step_drop(DropWorkload::Linear);
    drop(profiler);
    assert!(
        report.observed == 1_usize
            && report.after_drop_bytes < report.before_drop_bytes
            && report.module_drop_blocks == 0_u64,
        "linear: expected 1 drop_module span, live bytes released, and 0 drop blocks (observed={}, before={}, after={}, blocks={})",
        report.observed,
        report.before_drop_bytes,
        report.after_drop_bytes,
        report.module_drop_blocks
    );
}

/// Verify isolated zero-allocation `StepSlot::drop` on a branching + shared-tail graph.
fn measure_branching_step_drop() {
    let profiler = Profiler::builder().testing().build();
    let report = run_isolated_step_drop(DropWorkload::Branching);
    drop(profiler);
    assert!(
        report.observed == 1_usize
            && report.after_drop_bytes < report.before_drop_bytes
            && report.module_drop_blocks == 0_u64,
        "branching: expected 1 drop_module span, live bytes released, and 0 drop blocks (observed={}, before={}, after={}, blocks={})",
        report.observed,
        report.before_drop_bytes,
        report.after_drop_bytes,
        report.module_drop_blocks
    );
}

/// Verify isolated zero-allocation `StepSlot::drop` on a deep `WithFields` chain.
fn measure_with_fields_step_drop() {
    let profiler = Profiler::builder().testing().build();
    let report = run_isolated_step_drop(DropWorkload::WithFields);
    drop(profiler);
    assert!(
        report.observed == 1_usize
            && report.after_drop_bytes < report.before_drop_bytes
            && report.module_drop_blocks == 0_u64,
        "with_fields: expected 1 drop_module span, live bytes released, and 0 drop blocks (observed={}, before={}, after={}, blocks={})",
        report.observed,
        report.before_drop_bytes,
        report.after_drop_bytes,
        report.module_drop_blocks
    );
}

/// Execute one successful Starlark workload after warmup under an active `dhat` profiler and return its exact heap stats.
fn run_measured_success(label: &str, source: &str) -> EarlyRejectReport {
    let loader = allocations_support::new_loader();
    allocations_support::warmup_loader(&loader);
    let before = HeapStats::get();
    let rules = allocations_support::run_source_load(&loader, label, "rules/measured.star", source)
        .expect("measured success load must succeed");
    let after = HeapStats::get();
    drop(rules);
    let post_drop = HeapStats::get();
    drop(loader);
    EarlyRejectReport {
        total_allocated: after.total_bytes.saturating_sub(before.total_bytes),
        peak_live: after.max_bytes,
        before_curr: before.curr_bytes,
        after_drop_curr: post_drop.curr_bytes,
    }
}

/// Verify `[b.first() for _ in range(500)]` with a 16 KiB wrapper shares `BranchMetaHandle` (`total_bytes << 8 MiB`).
fn measure_branch_first_o1_sharing() {
    let profiler = Profiler::builder().testing().build();
    let rep = run_measured_success("alloc/branch-share", allocations_support::BRANCH_SHARE_SRC);
    drop(profiler);
    assert!(
        rep.total_allocated < 4_u64 * 1024_u64 * 1024_u64,
        "500 x b.first() with 16 KiB wrapper must share BranchMetaHandle O(1) (< 4 MiB, well below 8 MiB deep-clone), observed {} bytes",
        rep.total_allocated
    );
    assert!(
        rep.after_drop_curr <= rep.before_curr,
        "branch sharing load + drop must not leak live heap bytes (before={}, after={})",
        rep.before_curr,
        rep.after_drop_curr
    );
}

/// Verify `[g.contents() for _ in range(500)]` with a 16 KiB exclude shares `GlobScopeHandle` (`total_bytes << 8 MiB`).
fn measure_glob_contents_o1_sharing() {
    let profiler = Profiler::builder().testing().build();
    let rep = run_measured_success("alloc/glob-share", allocations_support::GLOB_SHARE_SRC);
    drop(profiler);
    assert!(
        rep.total_allocated < 4_u64 * 1024_u64 * 1024_u64,
        "500 x g.contents() with 16 KiB exclude must share GlobScopeHandle O(1) (< 4 MiB, well below 8 MiB deep-clone), observed {} bytes",
        rep.total_allocated
    );
    assert!(
        rep.after_drop_curr <= rep.before_curr,
        "glob sharing load + drop must not leak live heap bytes (before={}, after={})",
        rep.before_curr,
        rep.after_drop_curr
    );
}

/// Measured `dhat` allocation snapshot for one early-rejected budget bomb.
struct EarlyRejectReport {
    /// Total heap bytes allocated during the rejected Starlark load.
    total_allocated: u64,
    /// Peak live heap bytes observed during the rejected load.
    peak_live: usize,
    /// Live heap bytes before the measured rejected load.
    before_curr: usize,
    /// Live heap bytes after dropping the rejected error result.
    after_drop_curr: usize,
}

/// Run one early-rejection bomb expecting `expected_err` under an active `dhat` profiler and return its exact heap stats.
fn run_early_rejection_expecting(
    label: &str,
    source: &str,
    expected_err: &str,
) -> EarlyRejectReport {
    let loader = allocations_support::new_loader();
    allocations_support::warmup_loader(&loader);
    let before = HeapStats::get();
    let result = allocations_support::run_source_load(
        &loader,
        "alloc/early-reject",
        "rules/early_reject.star",
        source,
    );
    let after = HeapStats::get();
    assert!(
        matches!(&result, Err(BindingError::Evaluation(detail)) if detail.0.contains(expected_err)),
        "{label}: expected `{expected_err}` rejection, got {result:?}"
    );
    drop(result);
    let post_drop = HeapStats::get();
    drop(loader);
    EarlyRejectReport {
        total_allocated: after.total_bytes.saturating_sub(before.total_bytes),
        peak_live: after.max_bytes,
        before_curr: before.curr_bytes,
        after_drop_curr: post_drop.curr_bytes,
    }
}

/// Run one early-rejection budget bomb workload under an active `dhat` profiler and return its exact heap stats.
fn run_early_rejection_bomb(label: &str, source: &str) -> EarlyRejectReport {
    run_early_rejection_expecting(label, source, "native allocation budget")
}

/// Verify early rejection of nested/dict/glob bombs occurs BEFORE allocating huge owned payloads (`dhat` bounded).
fn measure_early_rejection_bounds() {
    let profiler = Profiler::builder().testing().build();
    let (worst_6mb, leaks_6mb) = run_bomb_batch(
        &allocations_support::EARLY_6MB_BOMBS,
        "native allocation budget",
    );
    let (worst_10mb, leaks_10mb) = run_bomb_batch(
        &allocations_support::EARLY_10MB_BOMBS,
        "native allocation budget",
    );
    drop(profiler);
    assert!(
        worst_6mb < 6_u64 * 1024_u64 * 1024_u64 && leaks_6mb == 0_usize,
        "through/dict/line/near-limit bombs must reject pre-allocation (< 6 MiB, 0 leaks), worst={worst_6mb}, leaks={leaks_6mb}"
    );
    assert!(
        worst_10mb < 10_u64 * 1024_u64 * 1024_u64 && leaks_10mb == 0_usize,
        "glob path_matches/vec-doubling bombs must reject pre-allocation (< 10 MiB, 0 leaks), worst={worst_10mb}, leaks={leaks_10mb}"
    );
}

/// Isolated `ArgWalkView::estimate_bytes` span statistics returned by [`run_estimate_zero_alloc_sample`].
struct EstimateWalkReport {
    /// Count of `estimate_arg_bytes` preflight spans observed.
    observed: usize,
    /// Total heap blocks allocated strictly inside `ArgWalkView::estimate_bytes`.
    walk_blocks: u64,
}

/// Run one Starlark workload under `ESTIMATE_ARGS_POINT` and return isolated `ArgWalkView::estimate_bytes` block counts.
fn run_estimate_zero_alloc_sample(label: &str, source: &str) -> EstimateWalkReport {
    let probe = DropStatsProbe::for_point(ESTIMATE_ARGS_POINT);
    let loader = allocations_support::new_probed_loader(probe.clone());
    let warmup = allocations_support::run_source_load(
        &loader,
        "alloc/est-warmup",
        "rules/est_warmup.star",
        source,
    )
    .expect("warmup estimate workload must succeed");
    drop(warmup);
    probe.reset();
    let rules =
        allocations_support::run_source_load(&loader, label, "rules/est_sample.star", source)
            .expect("measured estimate workload must succeed");
    drop(rules);
    let report = EstimateWalkReport {
        observed: probe.slot.observed.load(Ordering::Relaxed),
        walk_blocks: probe.slot.drop_blocks.load(Ordering::Relaxed),
    };
    drop(loader);
    drop(probe);
    report
}

/// Verify `ArgWalkView::estimate_bytes` allocates strictly 0 heap blocks across scalar, wide (32,767-elem list), and nested dict+list inputs.
fn measure_estimate_arg_bytes_zero_blocks() {
    let profiler = Profiler::builder().testing().build();
    let scalar = run_estimate_zero_alloc_sample(
        "alloc/est-scalar",
        r#"QUERY = query(select.line(inside = "comment"))"#,
    );
    let wide = run_estimate_zero_alloc_sample(
        "alloc/est-wide",
        r#"t = ["a"] * 32767
QUERY = query(select.line(inside = t))"#,
    );
    let nested_dict = run_estimate_zero_alloc_sample(
        "alloc/est-nested-dict",
        r#"QUERY = query(select.ast("fn").has(child("ident", through = [("paren", "expr", {"text": ["a", "b"]})])))"#,
    );
    drop(profiler);
    assert!(
        scalar.observed >= 1_usize,
        "scalar estimate_arg_bytes span must be observed"
    );
    assert_eq!(
        scalar.walk_blocks, 0_u64,
        "scalar ArgWalkView::estimate_bytes must allocate zero heap blocks"
    );
    assert!(
        wide.observed >= 1_usize,
        "wide 32767-element list estimate_arg_bytes span must be observed"
    );
    assert_eq!(
        wide.walk_blocks, 0_u64,
        "wide 32767-element list ArgWalkView::estimate_bytes must allocate zero heap blocks"
    );
    assert!(
        nested_dict.observed >= 1_usize,
        "nested dict+list estimate_arg_bytes span must be observed"
    );
    assert_eq!(
        nested_dict.walk_blocks, 0_u64,
        "nested dict+list ArgWalkView::estimate_bytes must allocate zero heap blocks"
    );
}

/// Verify streaming `select.glob("*.rs", path_matches = [m] * 24)` avoids the old 49+ MiB duplicate owned copy.
fn measure_glob_single_copy_peak() {
    let profiler = Profiler::builder().testing().build();
    let rep = run_measured_success(
        "alloc/glob-single-copy",
        allocations_support::GLOB_SINGLE_COPY_SRC,
    );
    drop(profiler);
    assert!(
        rep.peak_live < 36_usize * 1024_usize * 1024_usize,
        "24 MiB path_matches must stream into GlobScope once (< 36 MiB peak live, not 49+ MiB double copy), observed max_bytes={}",
        rep.peak_live
    );
    assert!(
        rep.after_drop_curr <= rep.before_curr,
        "streamed glob load + drop must not leak live heap bytes (before={}, after={})",
        rep.before_curr,
        rep.after_drop_curr
    );
}

/// Verify `query([s] * 1)` passes while `query([s] * 115)` with 3,000 inline-test wrappers rejects early under 10 MiB.
fn measure_wrapper_inline_tests_budget() {
    let profiler = Profiler::builder().testing().build();
    let loader = allocations_support::new_loader();
    let single_ok = allocations_support::run_source_load(
        &loader,
        "alloc/wrapper-single",
        "rules/wrapper_single.star",
        allocations_support::WRAPPER_SINGLE_ARM_SRC,
    );
    assert!(
        single_ok.is_ok(),
        "single arm with 3000 inline-test wrappers must succeed, got {single_ok:?}"
    );
    drop(single_ok);
    drop(loader);
    let bomb = run_early_rejection_bomb(
        "wrapper_115_arms",
        allocations_support::WRAPPER_115_ARMS_SRC,
    );
    drop(profiler);
    assert!(
        bomb.total_allocated < 18_u64 * 1024_u64 * 1024_u64
            && bomb.peak_live < 14_usize * 1024_usize * 1024_usize,
        "query([s]*115) with 3000 inline-test wrappers must reject before materializing (< 18 MiB total / < 14 MiB peak, not 48+ MiB), observed total_bytes={}, max_bytes={}",
        bomb.total_allocated,
        bomb.peak_live
    );
    assert!(
        bomb.after_drop_curr <= bomb.before_curr,
        "wrapper inline-test rejection must not leak live heap bytes"
    );
}

/// Run a slice of early-rejection bombs and return `(worst_allocated_bytes, live_byte_leak_count)`.
fn run_bomb_batch(cases: &[(&str, &str)], expected_err: &str) -> (u64, usize) {
    let mut worst = 0_u64;
    let mut leaks = 0_usize;
    for &(label, src) in cases {
        let rep = run_early_rejection_expecting(label, src, expected_err);
        worst = worst.max(rep.total_allocated);
        if rep.after_drop_curr > rep.before_curr {
            leaks = leaks.saturating_add(1_usize);
        }
    }
    (worst, leaks)
}

/// Verify ALL 5 string-list glob options reject `["x" * 11140] * 1500` in preflight and geometric `512` vs `513` doubling separates cleanly.
fn measure_glob_str_preflight_and_geometric_doubling() {
    let profiler = Profiler::builder().testing().build();
    let (worst_str_bytes, str_leak_count) = run_bomb_batch(
        &allocations_support::GLOB_STR_OPT_BOMBS,
        "native allocation budget",
    );
    let loader = allocations_support::new_loader();
    let ok_512 = allocations_support::run_source_load(
        &loader,
        "alloc/geom-512",
        "rules/geom_512.star",
        allocations_support::GEOMETRIC_512_SRC,
    );
    assert!(
        ok_512.is_ok(),
        "geometric boundary N=512 must succeed, got {ok_512:?}"
    );
    drop(ok_512);
    drop(loader);
    let rej_513 = run_early_rejection_bomb("geom_513", allocations_support::GEOMETRIC_513_SRC);
    drop(profiler);
    assert!(
        worst_str_bytes < 6_u64 * 1024_u64 * 1024_u64,
        "all 5 glob string-list options must reject in preflight (< 6 MiB, not ~16 MiB partial push), worst={worst_str_bytes}"
    );
    assert_eq!(
        str_leak_count, 0_usize,
        "rejected glob string-list loads must not leak live heap bytes"
    );
    assert!(
        rej_513.total_allocated < 8_u64 * 1024_u64 * 1024_u64,
        "geometric doubling N=513 must reject pre-push (< 8 MiB), observed total_bytes={}, max_bytes={}",
        rej_513.total_allocated,
        rej_513.peak_live
    );
    assert!(
        rej_513.after_drop_curr <= rej_513.before_curr,
        "geometric doubling N=513 rejection must not leak live heap bytes"
    );
}

/// Verify discriminating single-call `ESTIMATE_ARGS_POINT` rejection allocates `<= 2` diagnostic blocks and `<= 256` bytes.
fn measure_estimate_arg_bytes_rejection_blocks() {
    let profiler = Profiler::builder().testing().build();
    let probe = DropStatsProbe::for_point(ESTIMATE_ARGS_POINT);
    let loader = allocations_support::new_probed_loader(probe.clone());
    let warmup = allocations_support::run_source_load(
        &loader,
        "alloc/est-rej-warmup",
        "rules/est_rej_warmup.star",
        "QUERY = query(select.contents())",
    )
    .expect("warmup must succeed");
    drop(warmup);
    probe.reset();
    let before = HeapStats::get();
    let outcome = allocations_support::run_source_load(
        &loader,
        "alloc/est-rej",
        "rules/est_rej.star",
        allocations_support::ESTIMATOR_REJECT_SRC,
    );
    let observed = probe.slot.observed.load(Ordering::Relaxed);
    let walk_blocks = probe.slot.drop_blocks.load(Ordering::Relaxed);
    let walk_bytes = probe.slot.drop_bytes.load(Ordering::Relaxed);
    let detail_msg = match &outcome {
        Err(BindingError::Evaluation(detail)) => detail.0.as_ref(),
        other => panic!("estimator rejection must return Evaluation error, got {other:?}"),
    };
    assert!(
        detail_msg.contains("Traceback") && detail_msg.contains("select.contents"),
        "estimator rejection must preserve Starlark traceback context, got {detail_msg:?}"
    );
    let extracted_msg = detail_msg
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("error: "))
        .unwrap_or_else(|| panic!("expected `error: <msg>` diagnostic line in {detail_msg:?}"));
    assert_eq!(
        extracted_msg,
        allocations_support::ERR_NATIVE_BUDGET,
        "extracted diagnostic line must exactly equal ERR_NATIVE_BUDGET"
    );
    drop(outcome);
    let after_drop = HeapStats::get();
    drop(loader);
    drop(probe);
    drop(profiler);
    assert_eq!(
        observed, 1_usize,
        "discriminating single-call select.contents([x]*1200) must observe exactly 1 estimate_arg_bytes span"
    );
    assert!(
        walk_blocks <= 2_u64,
        "ArgWalkView::estimate_bytes rejection must allocate strictly diagnostic blocks (<= 2, zero worklist), observed {walk_blocks}"
    );
    assert!(
        walk_bytes <= 256_u64,
        "ArgWalkView::estimate_bytes rejection must allocate strictly <= 256 diagnostic bytes, observed {walk_bytes}"
    );
    assert!(
        after_drop.curr_bytes <= before.curr_bytes,
        "estimator rejection must not leak live heap bytes (before={}, after={})",
        before.curr_bytes,
        after_drop.curr_bytes
    );
}

/// Verify Round-13 whole-call mixed glob preflight, 30,000-arm query preflight, and branch seed/direct-tuple wrapper preflight.
fn measure_round13_whole_call_preflight_bounds() {
    let profiler = Profiler::builder().testing().build();
    let (worst_glob_bytes, glob_leaks) = run_bomb_batch(
        &allocations_support::MIXED_GLOB_ORDER_BOMBS,
        "native allocation budget",
    );
    let query_30000 = run_early_rejection_expecting(
        "query_30000_arena_bomb",
        allocations_support::QUERY_30000_ARENA_BOMB_SRC,
        "maximum node budget",
    );
    let direct_tuple_seed = run_early_rejection_bomb(
        allocations_support::BRANCH_WRAPPER_PREFLIGHT_BOMBS[0].0,
        allocations_support::BRANCH_WRAPPER_PREFLIGHT_BOMBS[0].1,
    );
    let list_tuple_seed = run_early_rejection_bomb(
        allocations_support::BRANCH_WRAPPER_PREFLIGHT_BOMBS[1].0,
        allocations_support::BRANCH_WRAPPER_PREFLIGHT_BOMBS[1].1,
    );
    let huge_base = run_measured_success(
        "alloc/direct-huge-base",
        allocations_support::DIRECT_HUGE_BASE_SRC,
    );
    let direct_tuple_huge = run_early_rejection_bomb(
        allocations_support::BRANCH_WRAPPER_PREFLIGHT_BOMBS[2].0,
        allocations_support::BRANCH_WRAPPER_PREFLIGHT_BOMBS[2].1,
    );
    drop(profiler);
    assert!(
        worst_glob_bytes < 8_u64 * 1024_u64 * 1024_u64 && glob_leaks == 0_usize,
        "mixed-option glob bombs in BOTH orders must reject pre-mutation (< 8 MiB, 0 leaks), worst={worst_glob_bytes}, leaks={glob_leaks}"
    );
    assert!(
        query_30000.total_allocated < 8_u64 * 1024_u64 * 1024_u64
            && query_30000.after_drop_curr <= query_30000.before_curr,
        "query([s]*30000) must reject in Phase-1 preflight (< 8 MiB, not 91 MiB), total_bytes={}",
        query_30000.total_allocated
    );
    assert!(
        direct_tuple_seed.total_allocated < 8_u64 * 1024_u64 * 1024_u64
            && list_tuple_seed.total_allocated < 8_u64 * 1024_u64 * 1024_u64,
        "branch seed-boundary wrapper bombs must reject pre-allocation (< 8 MiB), direct_seed={}, list_seed={}",
        direct_tuple_seed.total_allocated,
        list_tuple_seed.total_allocated
    );
    let direct_huge_delta = direct_tuple_huge
        .total_allocated
        .saturating_sub(huge_base.total_allocated);
    assert!(
        direct_huge_delta < 6_u64 * 1024_u64 * 1024_u64,
        "direct_tuple_huge_kind_and_dict must reject BEFORE allocating 6.35 MB WrapperStep::kind (delta < 6 MiB), total={}, base={}, delta={}, peak={}",
        direct_tuple_huge.total_allocated,
        huge_base.total_allocated,
        direct_huge_delta,
        direct_tuple_huge.peak_live
    );
    assert!(
        direct_tuple_seed.after_drop_curr <= direct_tuple_seed.before_curr
            && list_tuple_seed.after_drop_curr <= list_tuple_seed.before_curr
            && direct_tuple_huge.after_drop_curr <= direct_tuple_huge.before_curr,
        "branch wrapper rejections must not leak live heap bytes"
    );
}

/// Verify Round-14 cross-file (`count_by`, `has`), `flow_void`, and mixed `through`+`text` preflight allocation bounds.
fn measure_round14_cross_cond_and_nav_preflight_bounds() {
    let profiler = Profiler::builder().testing().build();
    let (worst_query_bytes, query_leaks) = run_bomb_batch(
        &allocations_support::ROUND14_QUERY_CAP_BOMBS,
        "maximum node budget",
    );
    let (worst_mixed_nav_bytes, nav_leaks) = run_bomb_batch(
        &allocations_support::ROUND14_MIXED_THROUGH_PRED_BOMBS,
        "native allocation budget",
    );
    drop(profiler);
    assert!(
        worst_query_bytes < 8_u64 * 1024_u64 * 1024_u64 && query_leaks == 0_usize,
        "cross-file count_by/has and flow_void bombs must reject in Phase-1 preflight (< 8 MiB, 0 leaks), worst={worst_query_bytes}, leaks={query_leaks}"
    );
    assert!(
        worst_mixed_nav_bytes < 8_u64 * 1024_u64 * 1024_u64 && nav_leaks == 0_usize,
        "branch and chained-nav mixed through+text bombs must reject pre-allocation (< 8 MiB, 0 leaks), worst={worst_mixed_nav_bytes}, leaks={nav_leaks}"
    );
}

/// Verify Round-15 `CheckAny`, multi-key cross `on`, variadic `has`/`no`, `through`+affix/line, and deferred `field(...)` axis bounds.
fn measure_round15_preflight_bounds() {
    let profiler = Profiler::builder().testing().build();
    let (worst_cap_bytes, cap_leaks) = run_bomb_batch(
        &allocations_support::ROUND15_NODE_CAP_BOMBS,
        "maximum node budget",
    );
    let (worst_budget_bytes, budget_leaks) = run_bomb_batch(
        &allocations_support::ROUND15_BUDGET_BOMBS,
        "native allocation budget",
    );
    let field_base = run_measured_success(
        "alloc/field-defer-base",
        allocations_support::FIELD_DEFER_BASE_SRC,
    );
    let field_bomb = run_early_rejection_bomb(
        "field_defer_9mb_axis",
        allocations_support::FIELD_DEFER_BOMB_SRC,
    );
    drop(profiler);
    assert!(
        worst_cap_bytes < 8_u64 * 1024_u64 * 1024_u64 && cap_leaks == 0_usize,
        "CheckAny 30k and variadic .no 4100 bombs must reject pre-allocation (< 8 MiB, 0 leaks), worst={worst_cap_bytes}, leaks={cap_leaks}"
    );
    assert!(
        worst_budget_bytes < 10_u64 * 1024_u64 * 1024_u64 && budget_leaks == 0_usize,
        "multi-key on, variadic .has, and through+starts_with/line bombs must reject pre-allocation (< 10 MiB, 0 leaks), worst={worst_budget_bytes}, leaks={budget_leaks}"
    );
    let field_delta = field_bomb
        .total_allocated
        .saturating_sub(field_base.total_allocated);
    assert!(
        field_delta < 4_u64 * 1024_u64 * 1024_u64
            && field_bomb.after_drop_curr <= field_bomb.before_curr,
        "field(6.35MB, through=...) must reject inside preflight_nav_args BEFORE allocating 6.35 MB StarAxis::Field (delta < 4 MiB, 0 leaks), total={}, base={}, delta={}",
        field_bomb.total_allocated,
        field_base.total_allocated,
        field_delta
    );
}

/// Verify Round-16..20 Phase-1 preflights (< 8 MiB) and AppliedPred/StepHandle/keyed-glob/TupleSet 32 MiB ceilings.
fn measure_round16_preflight_and_ceiling_bounds() {
    let profiler = Profiler::builder().testing().build();
    let (worst_early, early_leaks) = run_bomb_batch(
        &allocations_support::ROUND16_EARLY_CAP_BOMBS,
        "maximum node budget",
    );
    let (worst_bound, bound_leaks) = run_bomb_batch(
        &allocations_support::ROUND20_BOUND_PROP_EARLY_BOMBS,
        "valid only inside .span",
    );
    let mut worst_peak = 0_usize;
    let mut ceiling_leaks = 0_usize;
    for &(label, src) in &allocations_support::ROUND16_CEILING_BOMBS {
        let rep = run_early_rejection_bomb(label, src);
        worst_peak = worst_peak.max(rep.peak_live);
        if rep.after_drop_curr > rep.before_curr {
            ceiling_leaks = ceiling_leaks.saturating_add(1_usize);
        }
    }
    drop(profiler);
    assert!(
        worst_early.max(worst_bound) < 8_u64 * 1024_u64 * 1024_u64
            && early_leaks == 0_usize
            && bound_leaks == 0_usize,
        "Phase-1 node-cap and bound-prop bombs must reject pre-alloc (< 8 MiB, 0 leaks), worst_early={worst_early}, worst_bound={worst_bound}, leaks=({early_leaks}, {bound_leaks})"
    );
    assert!(
        worst_peak < 34_usize * 1024_usize * 1024_usize && ceiling_leaks == 0_usize,
        "affix, exact-vec, .no, keyed(g,g), and tuple-set modifier bombs must hold 32 MiB ceiling (< 34 MiB peak, 0 leaks), worst_peak={worst_peak}, leaks={ceiling_leaks}"
    );
}

ryo_replay::allocation_cases! {
    fn empty_load_refusal_allocates_zero_blocks() {
        measure_empty_refusal();
    }
    fn linear_step_chain_isolated_drop_allocates_zero_blocks() {
        measure_linear_step_drop();
    }
    fn branching_step_chain_isolated_drop_allocates_zero_blocks() {
        measure_branching_step_drop();
    }
    fn with_fields_step_chain_isolated_drop_allocates_zero_blocks() {
        measure_with_fields_step_drop();
    }
    fn branch_first_shares_wrapper_meta_without_amplifying_heap() {
        measure_branch_first_o1_sharing();
    }
    fn glob_contents_shares_scope_without_amplifying_heap() {
        measure_glob_contents_o1_sharing();
    }
    fn early_budget_rejection_bounds_heap_before_owned_allocation() {
        measure_early_rejection_bounds();
    }
    fn glob_path_matches_streams_single_owned_copy() {
        measure_glob_single_copy_peak();
    }
    fn estimate_arg_bytes_allocates_zero_heap_blocks_across_scalar_wide_and_nested_dict() {
        measure_estimate_arg_bytes_zero_blocks();
    }
    fn wrapper_inline_tests_115_arms_reject_early_with_bounded_heap() {
        measure_wrapper_inline_tests_budget();
    }
    fn glob_str_options_preflight_and_geometric_512_vs_513_enforce_bounds() {
        measure_glob_str_preflight_and_geometric_doubling();
    }
    fn estimate_arg_bytes_rejection_bounds_diagnostic_blocks_without_worklist() {
        measure_estimate_arg_bytes_rejection_blocks();
    }
    fn round13_whole_call_glob_query_and_branch_wrapper_preflights_enforce_bounds() {
        measure_round13_whole_call_preflight_bounds();
    }
    fn round14_cross_file_cond_field_and_mixed_nav_preflights_enforce_bounds() {
        measure_round14_cross_cond_and_nav_preflight_bounds();
    }
    fn round15_check_any_multi_key_variadic_and_deferred_field_preflights_enforce_bounds() {
        measure_round15_preflight_bounds();
    }
    fn round16_affix_slot_step_handle_glob_line_and_cumulative_cond_bounds() {
        measure_round16_preflight_and_ceiling_bounds();
    }
}

fn main() -> IoResult<()> {
    ryo_replay::run_allocations(&[ALLOCATION_CASES])
}
