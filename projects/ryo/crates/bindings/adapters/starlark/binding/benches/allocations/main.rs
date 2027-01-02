//! Dedicated heap allocation benchmark runner for `idiomatic-sh-ryo-binding-starlark-runtime`.

use self::sup::{BombBatchSummary, DropStatsProbe, ESTIMATE_ARGS_POINT, LoadAllocReport};
use core::sync::atomic::Ordering;
use dhat::{Alloc, HeapStats, Profiler};
use ryo_bindings::binding::errors::BindingError;
use std::hint;
use std::io::Result as IoResult;
use std::thread::{self, Builder, ThreadId};

/// Global heap profiler allocator for deterministic allocation measurements.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "../../tests/support/allocations/factory.rs"]
mod sup;

/// Verify that refusing an empty Starlark load request performs zero heap allocations.
fn measure_empty_refusal() {
    let loader = sup::new_loader();
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let outcome = hint::black_box(sup::run_empty_refusal(&loader));
    let live = HeapStats::get();
    sup::assert_empty_refusal(&outcome);
    drop(outcome);
    let after = HeapStats::get();
    drop(profiler);
    drop(loader);
    let total_blocks = live.total_blocks.saturating_sub(before.total_blocks);
    let total_bytes = live.total_bytes.saturating_sub(before.total_bytes);
    let max_bytes = live.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(
        total_blocks, 0_u64,
        "empty load request refusal must allocate zero heap blocks"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "empty load request refusal must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample("empty_refusal", max_bytes, total_blocks, total_bytes);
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
    /// Heap bytes allocated strictly between `enter(drop_module)` and `leave(drop_module)`.
    module_drop_bytes: u64,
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
fn run_isolated_step_drop(workload: DropWorkload) -> Result<IsolatedDropReport, String> {
    let probe = DropStatsProbe::new();
    let loader = sup::new_probed_loader(probe.clone());
    let run_once = || match workload {
        DropWorkload::Linear => sup::run_linear_chain_load(&loader),
        DropWorkload::Branching => sup::run_branching_chain_load(&loader),
        DropWorkload::WithFields => sup::run_with_fields_chain_load(&loader),
    };
    let run_on_small_stack = || -> Result<(ThreadId, HeapStats, HeapStats), String> {
        thread::scope(|scope| {
            let handle = Builder::new()
                .stack_size(256_usize * 1024_usize)
                .spawn_scoped(
                    scope,
                    || -> Result<(ThreadId, HeapStats, HeapStats), String> {
                        let tid = thread::current().id();
                        let rules =
                            run_once().map_err(|error| format!("256 KiB stack load: {error:?}"))?;
                        assert_eq!(rules.0.len(), 1_usize, "expected one loaded rule");
                        let pre_rules_drop = HeapStats::get();
                        drop(rules);
                        let post_rules_drop = HeapStats::get();
                        Ok((tid, pre_rules_drop, post_rules_drop))
                    },
                )
                .map_err(|error| format!("spawn 256 KiB stack worker: {error}"))?;
            handle
                .join()
                .map_err(|_payload| String::from("iterative drop panicked on 256 KiB stack"))?
        })
    };
    let (warmup_tid, ..) = run_on_small_stack()?;
    assert_ne!(
        warmup_tid,
        thread::current().id(),
        "warmup must run on spawned stack"
    );
    probe.reset();
    let pre_load = HeapStats::get();
    let (worker_thread, pre_rules_drop, post_rules_drop) = run_on_small_stack()?;
    let post_load = HeapStats::get();
    let drop_thread = probe.slot.drop_thread.lock().ok().and_then(|guard| *guard);
    let report = IsolatedDropReport {
        observed: probe.slot.observed.load(Ordering::Relaxed),
        module_drop_blocks: probe.slot.drop_blocks.load(Ordering::Relaxed),
        module_drop_bytes: probe.slot.drop_bytes.load(Ordering::Relaxed),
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
        "drop must run on worker thread"
    );
    assert_eq!(
        report.rules_drop_blocks, 0_u64,
        "drop(rules) must allocate 0 blocks"
    );
    assert_eq!(
        report.post_rules_curr_bytes, report.pre_load_curr_bytes,
        "load+drop must retain 0 bytes"
    );
    Ok(report)
}

/// Emit BMF sample for an isolated step-drop run.
fn emit_step_drop(sample: &str, report: &IsolatedDropReport) {
    ryo_replay::emit_allocation_sample(
        sample,
        0_usize,
        report.module_drop_blocks,
        report.module_drop_bytes,
    );
}

/// Emit BMF sample for a measured load report.
fn emit_load(sample: &str, rep: &LoadAllocReport) {
    ryo_replay::emit_allocation_sample(
        sample,
        rep.peak_live,
        rep.total_blocks,
        rep.total_allocated,
    );
}

/// Emit BMF sample for a measured bomb batch.
fn emit_batch(sample: &str, batch: &BombBatchSummary) {
    ryo_replay::emit_allocation_sample(
        sample,
        batch.worst_peak,
        batch.worst_blocks,
        batch.worst_bytes,
    );
}

/// Verify isolated zero-allocation `StepSlot::drop` on a deep linear chain.
fn measure_linear_step_drop() -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let report = run_isolated_step_drop(DropWorkload::Linear)?;
    drop(profiler);
    assert!(
        report.observed == 1_usize
            && report.after_drop_bytes < report.before_drop_bytes
            && report.module_drop_blocks == 0_u64,
        "linear drop must release bytes with 0 blocks"
    );
    emit_step_drop("step_drop/linear", &report);
    Ok(())
}

/// Verify isolated zero-allocation `StepSlot::drop` on a branching + shared-tail graph.
fn measure_branching_step_drop() -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let report = run_isolated_step_drop(DropWorkload::Branching)?;
    drop(profiler);
    assert!(
        report.observed == 1_usize
            && report.after_drop_bytes < report.before_drop_bytes
            && report.module_drop_blocks == 0_u64,
        "branching drop must release bytes with 0 blocks"
    );
    emit_step_drop("step_drop/branching", &report);
    Ok(())
}

/// Verify isolated zero-allocation `StepSlot::drop` on a deep `WithFields` chain.
fn measure_with_fields_step_drop() -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let report = run_isolated_step_drop(DropWorkload::WithFields)?;
    drop(profiler);
    assert!(
        report.observed == 1_usize
            && report.after_drop_bytes < report.before_drop_bytes
            && report.module_drop_blocks == 0_u64,
        "with_fields drop must release bytes with 0 blocks"
    );
    emit_step_drop("step_drop/with_fields", &report);
    Ok(())
}

/// Verify `[b.first() for _ in range(500)]` with a 16 KiB wrapper shares `BranchMetaHandle` without leaking.
fn measure_branch_first_o1_sharing() -> Result<(), String> {
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let rep = sup::measure_loaded_success(&loader, "alloc/branch-share", sup::BRANCH_SHARE_SRC)?;
    drop(profiler);
    drop(loader);
    assert!(
        rep.after_drop_curr <= rep.before_curr,
        "branch sharing must not leak live heap bytes"
    );
    emit_load("sharing/branch_first", &rep);
    Ok(())
}

/// Verify `[g.contents() for _ in range(500)]` with a 16 KiB exclude shares `GlobScopeHandle` without leaking.
fn measure_glob_contents_o1_sharing() -> Result<(), String> {
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let rep = sup::measure_loaded_success(&loader, "alloc/glob-share", sup::GLOB_SHARE_SRC)?;
    drop(profiler);
    drop(loader);
    assert!(
        rep.after_drop_curr <= rep.before_curr,
        "glob sharing must not leak live heap bytes"
    );
    emit_load("sharing/glob_contents", &rep);
    Ok(())
}

/// Verify early rejection of nested/dict/glob bombs occurs cleanly with zero leaks and emits isolated BMF metrics.
fn measure_early_rejection_bounds() {
    let (first_label, first_src) = sup::EARLY_6MB_BOMBS[0];
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let first =
        sup::measure_early_rejection(&loader, first_label, first_src, "native allocation budget");
    drop(profiler);
    drop(loader);
    let batch_small = sup::merge_bomb_report(
        first,
        sup::run_isolated_bomb_batch(&sup::EARLY_6MB_BOMBS[1..], "native allocation budget"),
    );
    let batch_glob =
        sup::run_isolated_bomb_batch(&sup::EARLY_10MB_BOMBS, "native allocation budget");
    assert_eq!(
        batch_small.leaks + batch_glob.leaks,
        0_usize,
        "early-rejection bombs must retain zero live bytes"
    );
    emit_batch("early_reject/nested_dict_line", &batch_small);
    emit_batch("early_reject/glob_doubling", &batch_glob);
}

/// Isolated `ArgWalkView::estimate_bytes` span statistics returned by [`run_estimate_zero_alloc_sample`].
struct EstimateWalkReport {
    /// Count of `estimate_arg_bytes` preflight spans observed.
    observed: usize,
    /// Total heap blocks allocated strictly inside `ArgWalkView::estimate_bytes`.
    walk_blocks: u64,
    /// Total heap bytes allocated strictly inside `ArgWalkView::estimate_bytes`.
    walk_bytes: u64,
}

/// Run one Starlark workload under `ESTIMATE_ARGS_POINT` and return isolated `ArgWalkView::estimate_bytes` counts.
fn run_estimate_zero_alloc_sample(label: &str, source: &str) -> Result<EstimateWalkReport, String> {
    let probe = DropStatsProbe::for_point(ESTIMATE_ARGS_POINT);
    let loader = sup::new_probed_loader(probe.clone());
    let warmup = sup::run_source_load(&loader, "alloc/est-warmup", "rules/est_warmup.star", source)
        .map_err(|error| format!("{label}: warmup estimate failed: {error:?}"))?;
    drop(warmup);
    probe.reset();
    let rules = sup::run_source_load(&loader, label, "rules/est_sample.star", source)
        .map_err(|error| format!("{label}: measured estimate failed: {error:?}"))?;
    drop(rules);
    let report = EstimateWalkReport {
        observed: probe.slot.observed.load(Ordering::Relaxed),
        walk_blocks: probe.slot.drop_blocks.load(Ordering::Relaxed),
        walk_bytes: probe.slot.drop_bytes.load(Ordering::Relaxed),
    };
    drop(loader);
    drop(probe);
    Ok(report)
}

/// Verify `ArgWalkView::estimate_bytes` allocates strictly 0 heap blocks across scalar, wide (32,767-elem list), and nested dict+list inputs.
fn measure_estimate_arg_bytes_zero_blocks() -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let scalar = run_estimate_zero_alloc_sample(
        "alloc/est-scalar",
        r#"QUERY = query(select.line(inside = "comment"))"#,
    )?;
    let wide = run_estimate_zero_alloc_sample(
        "alloc/est-wide",
        r#"t = ["a"] * 32767
QUERY = query(select.line(inside = t))"#,
    )?;
    let nested_dict = run_estimate_zero_alloc_sample(
        "alloc/est-nested-dict",
        r#"QUERY = query(select.ast("fn").has(child("ident", through = [("paren", "expr", {"text": ["a", "b"]})])))"#,
    )?;
    drop(profiler);
    assert!(
        scalar.observed >= 1_usize && wide.observed >= 1_usize && nested_dict.observed >= 1_usize,
        "all estimate_arg_bytes spans must be observed"
    );
    assert_eq!(
        scalar.walk_blocks + wide.walk_blocks + nested_dict.walk_blocks,
        0_u64,
        "ArgWalkView::estimate_bytes must allocate 0 blocks"
    );
    ryo_replay::emit_allocation_sample(
        "estimate_arg_bytes/zero_alloc",
        0_usize,
        scalar.walk_blocks + wide.walk_blocks + nested_dict.walk_blocks,
        scalar.walk_bytes + wide.walk_bytes + nested_dict.walk_bytes,
    );
    Ok(())
}

/// Measure streaming `select.glob("*.rs", path_matches = [m] * 24)` single-copy peak with zero leaks.
fn measure_glob_single_copy_peak() -> Result<(), String> {
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let rep =
        sup::measure_loaded_success(&loader, "alloc/glob-single-copy", sup::GLOB_SINGLE_COPY_SRC)?;
    drop(profiler);
    drop(loader);
    assert!(
        rep.after_drop_curr <= rep.before_curr,
        "streamed glob must not leak live heap bytes"
    );
    emit_load("glob/single_copy_peak", &rep);
    Ok(())
}

/// Verify `query([s] * 1)` passes while `query([s] * 115)` with 3,000 inline-test wrappers rejects early with zero leaks.
fn measure_wrapper_inline_tests_budget() {
    let control_loader = sup::new_loader();
    let single_ok = sup::run_source_load(
        &control_loader,
        "alloc/wrapper-single",
        "rules/wrapper_single.star",
        sup::WRAPPER_SINGLE_ARM_SRC,
    );
    assert!(
        matches!(single_ok, Ok(_)),
        "single arm with 3000 wrappers must succeed, got {single_ok:?}"
    );
    drop(single_ok);
    drop(control_loader);
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let bomb = sup::measure_early_rejection(
        &loader,
        "wrapper_115_arms",
        sup::WRAPPER_115_ARMS_SRC,
        "native allocation budget",
    );
    drop(profiler);
    drop(loader);
    assert!(
        bomb.after_drop_curr <= bomb.before_curr,
        "wrapper inline-test rejection must not leak"
    );
    emit_load("wrapper_inline_tests/reject_115_arms", &bomb);
}

/// Verify ALL 5 string-list glob options reject `["x" * 11140] * 1500` in preflight and geometric `512` vs `513` doubling separates cleanly.
fn measure_glob_str_preflight_and_geometric_doubling() {
    let str_batch =
        sup::run_isolated_bomb_batch(&sup::GLOB_STR_OPT_BOMBS, "native allocation budget");
    let control_loader = sup::new_loader();
    let ok_512 = sup::run_source_load(
        &control_loader,
        "alloc/geom-512",
        "rules/geom_512.star",
        sup::GEOMETRIC_512_SRC,
    );
    assert!(
        matches!(ok_512, Ok(_)),
        "geometric boundary N=512 must succeed, got {ok_512:?}"
    );
    drop(ok_512);
    drop(control_loader);
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let rej_513 = sup::measure_early_rejection(
        &loader,
        "geom_513",
        sup::GEOMETRIC_513_SRC,
        "native allocation budget",
    );
    drop(profiler);
    drop(loader);
    assert_eq!(
        str_batch.leaks, 0_usize,
        "glob string-list loads must not leak"
    );
    assert!(
        rej_513.after_drop_curr <= rej_513.before_curr,
        "geometric N=513 rejection must not leak"
    );
    emit_batch("glob/str_opt_preflight", &str_batch);
    emit_load("glob/geometric_513_reject", &rej_513);
}

/// Measure discriminating single-call `ESTIMATE_ARGS_POINT` rejection diagnostic allocations with zero leaks.
fn measure_estimate_arg_bytes_rejection_blocks() -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let probe = DropStatsProbe::for_point(ESTIMATE_ARGS_POINT);
    let loader = sup::new_probed_loader(probe.clone());
    let warmup = sup::run_source_load(
        &loader,
        "alloc/est-rej-warmup",
        "rules/est_rej_warmup.star",
        "QUERY = query(select.contents())",
    )
    .map_err(|error| format!("warmup failed: {error:?}"))?;
    drop(warmup);
    probe.reset();
    let before = HeapStats::get();
    let outcome = sup::run_source_load(
        &loader,
        "alloc/est-rej",
        "rules/est_rej.star",
        sup::ESTIMATOR_REJECT_SRC,
    );
    let observed = probe.slot.observed.load(Ordering::Relaxed);
    let walk_blocks = probe.slot.drop_blocks.load(Ordering::Relaxed);
    let walk_bytes = probe.slot.drop_bytes.load(Ordering::Relaxed);
    let detail_msg = match &outcome {
        Err(BindingError::Evaluation(detail)) => detail.0.as_ref(),
        other => {
            return Err(format!(
                "estimator rejection must return Evaluation error, got {other:?}"
            ));
        }
    };
    assert!(
        detail_msg.contains("Traceback") && detail_msg.contains("select.contents"),
        "missing Starlark traceback"
    );
    let extracted_msg = detail_msg
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("error: "))
        .ok_or_else(|| format!("expected `error: <msg>` diagnostic line in {detail_msg:?}"))?;
    assert_eq!(
        extracted_msg,
        sup::ERR_NATIVE_BUDGET,
        "extracted diagnostic mismatch"
    );
    drop(outcome);
    let after_drop = HeapStats::get();
    drop(loader);
    drop(probe);
    drop(profiler);
    assert_eq!(
        observed, 1_usize,
        "must observe exactly 1 estimate_arg_bytes span"
    );
    assert!(
        after_drop.curr_bytes <= before.curr_bytes,
        "estimator rejection must not leak live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "estimate_arg_bytes/rejection_diagnostic",
        usize::try_from(walk_bytes).unwrap_or(usize::MAX),
        walk_blocks,
        walk_bytes,
    );
    Ok(())
}

/// Measure whole-call mixed glob preflight, 30,000-arm query preflight, and branch seed/direct-tuple wrapper preflight.
fn measure_round13_whole_call_preflight_bounds() -> Result<(), String> {
    let glob_batch =
        sup::run_isolated_bomb_batch(&sup::MIXED_GLOB_ORDER_BOMBS, "native allocation budget");
    let query_30000 = sup::run_isolated_early_rejection(
        "query_30000_arena_bomb",
        sup::QUERY_30000_ARENA_BOMB_SRC,
        "maximum node budget",
    );
    let direct_tuple_seed = sup::run_isolated_early_rejection(
        sup::BRANCH_WRAPPER_PREFLIGHT_BOMBS[0].0,
        sup::BRANCH_WRAPPER_PREFLIGHT_BOMBS[0].1,
        "native allocation budget",
    );
    let list_tuple_seed = sup::run_isolated_early_rejection(
        sup::BRANCH_WRAPPER_PREFLIGHT_BOMBS[1].0,
        sup::BRANCH_WRAPPER_PREFLIGHT_BOMBS[1].1,
        "native allocation budget",
    );
    let huge_base = sup::run_isolated_success("alloc/direct-huge-base", sup::DIRECT_HUGE_BASE_SRC)?;
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let direct_tuple_huge = sup::measure_early_rejection(
        &loader,
        sup::BRANCH_WRAPPER_PREFLIGHT_BOMBS[2].0,
        sup::BRANCH_WRAPPER_PREFLIGHT_BOMBS[2].1,
        "native allocation budget",
    );
    drop(profiler);
    drop(loader);
    assert_eq!(
        glob_batch.leaks, 0_usize,
        "mixed-option glob bombs must not leak"
    );
    assert!(
        query_30000.after_drop_curr <= query_30000.before_curr
            && direct_tuple_seed.after_drop_curr <= direct_tuple_seed.before_curr
            && list_tuple_seed.after_drop_curr <= list_tuple_seed.before_curr
            && direct_tuple_huge.after_drop_curr <= direct_tuple_huge.before_curr,
        "round13 rejections must not leak live heap bytes"
    );
    emit_batch("preflight/mixed_glob_order", &glob_batch);
    emit_load("preflight/query_30000_arena", &query_30000);
    ryo_replay::emit_allocation_sample(
        "preflight/branch_wrapper_seed",
        direct_tuple_seed.peak_live.max(list_tuple_seed.peak_live),
        direct_tuple_seed
            .total_blocks
            .max(list_tuple_seed.total_blocks),
        direct_tuple_seed
            .total_allocated
            .max(list_tuple_seed.total_allocated),
    );
    ryo_replay::emit_allocation_sample(
        "preflight/branch_wrapper_direct_huge_delta",
        direct_tuple_huge
            .peak_live
            .saturating_sub(huge_base.peak_live),
        direct_tuple_huge
            .total_blocks
            .saturating_sub(huge_base.total_blocks),
        direct_tuple_huge
            .total_allocated
            .saturating_sub(huge_base.total_allocated),
    );
    Ok(())
}

/// Measure cross-file (`count_by`, `has`), `flow_void`, and mixed `through`+`text` preflight allocations.
fn measure_round14_cross_cond_and_nav_preflight_bounds() {
    let (first_label, first_src) = sup::ROUND14_QUERY_CAP_BOMBS[0];
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let first =
        sup::measure_early_rejection(&loader, first_label, first_src, "maximum node budget");
    drop(profiler);
    drop(loader);
    let query_batch = sup::merge_bomb_report(
        first,
        sup::run_isolated_bomb_batch(&sup::ROUND14_QUERY_CAP_BOMBS[1..], "maximum node budget"),
    );
    let nav_batch = sup::run_isolated_bomb_batch(
        &sup::ROUND14_MIXED_THROUGH_PRED_BOMBS,
        "native allocation budget",
    );
    assert_eq!(
        query_batch.leaks + nav_batch.leaks,
        0_usize,
        "round14 bombs must not leak live bytes"
    );
    emit_batch("preflight/cross_cond_query_cap", &query_batch);
    emit_batch("preflight/mixed_through_pred", &nav_batch);
}

/// Measure `CheckAny`, multi-key cross `on`, variadic `has`/`no`, `through`+affix/line, and deferred `field(...)` axis allocations.
fn measure_round15_preflight_bounds() -> Result<(), String> {
    let cap_batch =
        sup::run_isolated_bomb_batch(&sup::ROUND15_NODE_CAP_BOMBS, "maximum node budget");
    let budget_batch =
        sup::run_isolated_bomb_batch(&sup::ROUND15_BUDGET_BOMBS, "native allocation budget");
    let field_base =
        sup::run_isolated_success("alloc/field-defer-base", sup::FIELD_DEFER_BASE_SRC)?;
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let field_bomb = sup::measure_early_rejection(
        &loader,
        "field_defer_9mb_axis",
        sup::FIELD_DEFER_BOMB_SRC,
        "native allocation budget",
    );
    drop(profiler);
    drop(loader);
    assert_eq!(
        cap_batch.leaks + budget_batch.leaks,
        0_usize,
        "round15 bombs must not leak live bytes"
    );
    assert!(
        field_bomb.after_drop_curr <= field_bomb.before_curr,
        "deferred field axis must not leak"
    );
    emit_batch("preflight/check_any_and_variadic_no", &cap_batch);
    emit_batch("preflight/multi_key_and_variadic_has", &budget_batch);
    ryo_replay::emit_allocation_sample(
        "preflight/deferred_field_axis_delta",
        field_bomb.peak_live.saturating_sub(field_base.peak_live),
        field_bomb
            .total_blocks
            .saturating_sub(field_base.total_blocks),
        field_bomb
            .total_allocated
            .saturating_sub(field_base.total_allocated),
    );
    Ok(())
}

/// Measure Phase-1 preflights and `AppliedPred`/`StepHandle`/keyed-glob/`TupleSet` budget ceilings.
fn measure_round16_preflight_and_ceiling_bounds() {
    let (first_label, first_src) = sup::ROUND16_EARLY_CAP_BOMBS[0];
    let loader = sup::new_loader();
    sup::warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let first =
        sup::measure_early_rejection(&loader, first_label, first_src, "maximum node budget");
    drop(profiler);
    drop(loader);
    let early_batch = sup::merge_bomb_report(
        first,
        sup::run_isolated_bomb_batch(&sup::ROUND16_EARLY_CAP_BOMBS[1..], "maximum node budget"),
    );
    let bound_batch = sup::run_isolated_bomb_batch(
        &sup::ROUND20_BOUND_PROP_EARLY_BOMBS,
        "valid only inside .span",
    );
    let ceiling_batch =
        sup::run_isolated_bomb_batch(&sup::ROUND16_CEILING_BOMBS, "native allocation budget");
    assert_eq!(
        early_batch.leaks + bound_batch.leaks,
        0_usize,
        "Phase-1 node-cap and bound-prop bombs must retain zero live heap bytes"
    );
    assert_eq!(
        ceiling_batch.leaks, 0_usize,
        "affix, exact-vec, .no, keyed(g,g), and tuple-set modifier bombs must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "preflight/phase1_node_cap_and_bound_prop",
        early_batch.worst_peak.max(bound_batch.worst_peak),
        early_batch.worst_blocks.max(bound_batch.worst_blocks),
        early_batch.worst_bytes.max(bound_batch.worst_bytes),
    );
    ryo_replay::emit_allocation_sample(
        "preflight/cumulative_cond_ceiling",
        ceiling_batch.worst_peak,
        ceiling_batch.worst_blocks,
        ceiling_batch.worst_bytes,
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
