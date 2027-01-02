//! Allocation support builders constructing isolated Starlark refusal and `StepSlot::drop` workloads.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use dhat::{HeapStats, Profiler};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo::query::RuleId;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort;
use ryo_bindings::binding::types::{LoadedRules, Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

/// Point name emitted strictly around Starlark `Module` teardown (when live `StepSlot` graphs drop).
pub(crate) const DROP_MODULE_POINT: &str = "ryo_binding_starlark_runtime::outbound::vm::adapters::starlark_rust::adapter::VmStarlarkRustAdapter.drop_module";

/// Point name emitted strictly around zero-allocation `ArgWalkView::estimate_bytes` preflight.
pub(crate) const ESTIMATE_ARGS_POINT: &str =
    "ryo_binding_starlark_runtime::factory::VmBridge.estimate_arg_bytes";

/// Pre-allocated atomic counters populated strictly across one isolated `Instruments` span.
#[derive(Debug)]
pub(crate) struct DropStatsSlot {
    /// Target `PointName` watched by this probe.
    pub(crate) target: &'static str,
    /// Number of target spans observed.
    pub(crate) observed: AtomicUsize,
    /// Cumulative heap blocks allocated strictly between `enter(target)` and `leave(target)`.
    pub(crate) drop_blocks: AtomicU64,
    /// Cumulative heap bytes allocated strictly between `enter(target)` and `leave(target)`.
    pub(crate) drop_bytes: AtomicU64,
    /// Live heap bytes immediately before the last `enter(target)`.
    pub(crate) before_bytes: AtomicUsize,
    /// Live heap bytes immediately after the last `leave(target)`.
    pub(crate) after_bytes: AtomicUsize,
    /// Thread id on which the target span actually executed (proving 256 KiB stack execution).
    pub(crate) drop_thread: Mutex<Option<ThreadId>>,
}

/// Zero-allocation `Instruments` probe snapshotting `HeapStats::get()` strictly around a target point.
#[derive(Clone, Debug)]
pub(crate) struct DropStatsProbe {
    /// Shared pre-allocated snapshot slot.
    pub(crate) slot: Arc<DropStatsSlot>,
}

/// Span token returned by [`DropStatsProbe::enter`].
pub(crate) enum DropToken {
    /// Non-target point ignored without sampling `dhat`.
    Ignored,
    /// Target span carrying the pre-entry `HeapStats` snapshot.
    Watching(HeapStats),
}

impl DropStatsProbe {
    /// Allocate a fresh zero-overhead probe watching `DROP_MODULE_POINT`.
    pub(crate) fn new() -> Self {
        Self::for_point(DROP_MODULE_POINT)
    }

    /// Allocate a fresh zero-overhead probe watching `target`.
    pub(crate) fn for_point(target: &'static str) -> Self {
        Self {
            slot: Arc::new(DropStatsSlot {
                target,
                observed: AtomicUsize::new(0_usize),
                drop_blocks: AtomicU64::new(0_u64),
                drop_bytes: AtomicU64::new(0_u64),
                before_bytes: AtomicUsize::new(0_usize),
                after_bytes: AtomicUsize::new(0_usize),
                drop_thread: Mutex::new(None),
            }),
        }
    }

    /// Reset recorded counters before a measured sample.
    pub(crate) fn reset(&self) {
        self.slot.observed.store(0_usize, Ordering::Relaxed);
        self.slot.drop_blocks.store(0_u64, Ordering::Relaxed);
        self.slot.drop_bytes.store(0_u64, Ordering::Relaxed);
        self.slot.before_bytes.store(0_usize, Ordering::Relaxed);
        self.slot.after_bytes.store(0_usize, Ordering::Relaxed);
        if let Ok(mut guard) = self.slot.drop_thread.lock() {
            *guard = None;
        }
    }
}

impl Instruments for DropStatsProbe {
    type Start = DropToken;

    fn enter(&self, point: PointName) -> Self::Start {
        if point == PointName::from(self.slot.target) {
            DropToken::Watching(HeapStats::get())
        } else {
            DropToken::Ignored
        }
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if let DropToken::Watching(before) = start {
            let after = HeapStats::get();
            let delta = after.total_blocks.saturating_sub(before.total_blocks);
            let prev_blocks = self.slot.drop_blocks.load(Ordering::Relaxed);
            self.slot
                .drop_blocks
                .store(prev_blocks.saturating_add(delta), Ordering::Relaxed);
            let delta_bytes = after.total_bytes.saturating_sub(before.total_bytes);
            let prev_bytes = self.slot.drop_bytes.load(Ordering::Relaxed);
            self.slot
                .drop_bytes
                .store(prev_bytes.saturating_add(delta_bytes), Ordering::Relaxed);
            self.slot
                .before_bytes
                .store(before.curr_bytes, Ordering::Relaxed);
            self.slot
                .after_bytes
                .store(after.curr_bytes, Ordering::Relaxed);
            if let Ok(mut guard) = self.slot.drop_thread.lock() {
                *guard = Some(thread::current().id());
            }
            let next_observed = self
                .slot
                .observed
                .load(Ordering::Relaxed)
                .saturating_add(1_usize);
            self.slot.observed.store(next_observed, Ordering::Relaxed);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Construct a reusable Starlark loader outside the per-call allocation measurement window.
pub(crate) fn new_loader() -> impl BindingServicePort {
    ryo_binding_starlark_runtime::factory::new(Off)
}

/// Construct a reusable Starlark loader wired to a custom `Instruments` probe.
pub(crate) fn new_probed_loader<I>(instruments: I) -> impl BindingServicePort
where
    I: Instruments + Debug + Send + Sync + 'static,
{
    ryo_binding_starlark_runtime::factory::new(instruments)
}

/// Execute an empty-request refusal through `loader`.
pub(crate) fn run_empty_refusal(
    loader: &impl BindingServicePort,
) -> Result<LoadedRules, BindingError> {
    loader.load(Request {
        entries: Vec::new(),
        libraries: BTreeMap::new(),
    })
}

/// Assert the empty refusal matches `BindingError::EmptyEntries`.
pub(crate) fn assert_empty_refusal(result: &Result<LoadedRules, BindingError>) {
    assert_eq!(result, &Err(BindingError::EmptyEntries));
}

/// Load a deep linear `StepHandle` chain (`300` chained steps) through `loader`.
pub(crate) fn run_linear_chain_load(
    loader: &impl BindingServicePort,
) -> Result<LoadedRules, BindingError> {
    let source = r#"
def _build():
    s = select.ast("ident")
    for _ in range(300):
        s = s.is_first()
    return query(s)

QUERY = _build()
"#;
    loader.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("alloc/linear-chain"),
            path: ScriptFile::from("rules/linear_chain.star"),
            source: Source::from(source),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

/// Load a deep branching + shared-tail `StepHandle` graph through `loader`.
pub(crate) fn run_branching_chain_load(
    loader: &impl BindingServicePort,
) -> Result<LoadedRules, BindingError> {
    let source = r#"
def _build():
    s = select.ast("ident")
    for _ in range(250):
        s = s.is_first()
    fork = s
    for _ in range(100):
        fork = fork.is_last()
    b = child("ident").is_first()
    for _ in range(40):
        b = child("ident").is_last().has(b)
    dropped_tree = select.ast("ident").is_first()
    for _ in range(40):
        dropped_tree = dropped_tree.is_last().has(child("ident").is_first().has(b))
    if dropped_tree != None:
        return query(s.has(b), unless = fork)
    return query(s)

QUERY = _build()
"#;
    loader.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("alloc/branching-chain"),
            path: ScriptFile::from("rules/branching_chain.star"),
            source: Source::from(source),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

/// Load a deep `WithFields` `StepHandle` chain (`150` `with_fields` steps owning compound `FactExpr`s) through `loader`.
pub(crate) fn run_with_fields_chain_load(
    loader: &impl BindingServicePort,
) -> Result<LoadedRules, BindingError> {
    let source = r#"
def _build():
    s = select.ast("ident")
    expr = concat(lower("payload_prefix_"), strip_prefix(lower("payload_literal"), "payload_"))
    for _ in range(150):
        s = s.with_fields(k = expr, n = char_len(expr) + 1)
    return query(s)

QUERY = _build()
"#;
    run_source_load(
        loader,
        "alloc/with-fields-chain",
        "rules/with_fields_chain.star",
        source,
    )
}

/// Warm up one-time Starlark parser/evaluator/symbol/traceback tables on `loader` before `HeapStats` snapshotting.
pub(crate) fn warmup_loader(loader: &impl BindingServicePort) {
    let ok = run_source_load(
        loader,
        "alloc/warmup",
        "rules/warmup.star",
        r#"def _build():
    g = select.glob("*")
    s = select.ast("fn", starts_with = ["a", "b"], line = gt(0)).is_only().flow_void()
    for _ in range(2):
        s = s.is_only()
    c = s.has(s, on = "text")
    f = field("callee", text = not_("z"))
    m = not_([["a"]])
    return query([select.contents(), keyed(g, g), s.span(s.line_start, s.next_line).has(f, s.text.is_(m)).no(child("comment")), s.count(1, by = "text"), s.cycles(from_ = "text", to = "text"), c])
QUERY = _build()"#,
    );
    assert!(matches!(ok, Ok(_)), "warmup load must succeed: {ok:?}");
    drop(ok);
    let err = run_source_load(
        loader,
        "alloc/warmup-err",
        "rules/warmup_err.star",
        "def _w():\n    return query(1)\nQUERY = _w()",
    );
    assert!(matches!(err, Err(_)), "warmup err load must fail");
    drop(err);
}

/// Load a single Starlark source rule through `loader` for targeted allocation measurements.
pub(crate) fn run_source_load(
    loader: &impl BindingServicePort,
    rule_id: &str,
    path: &str,
    source: &str,
) -> Result<LoadedRules, BindingError> {
    loader.load(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from(rule_id),
            path: ScriptFile::from(path),
            source: Source::from(source),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

/// Measured `dhat` allocation snapshot for one isolated Starlark load workload.
pub(crate) struct LoadAllocReport {
    /// Total heap blocks allocated during the measured Starlark load.
    pub(crate) total_blocks: u64,
    /// Total heap bytes allocated during the measured Starlark load.
    pub(crate) total_allocated: u64,
    /// Peak live heap bytes observed during the measured load.
    pub(crate) peak_live: usize,
    /// Live heap bytes before the measured load.
    pub(crate) before_curr: usize,
    /// Live heap bytes after dropping the load outcome.
    pub(crate) after_drop_curr: usize,
}

/// Aggregate peak counters and leak count across a batch of early-rejection bombs.
pub(crate) struct BombBatchSummary {
    /// Worst peak live heap bytes observed across the batch.
    pub(crate) worst_peak: usize,
    /// Worst total blocks allocated across the batch.
    pub(crate) worst_blocks: u64,
    /// Worst total bytes allocated across the batch.
    pub(crate) worst_bytes: u64,
    /// Number of cases that retained live heap bytes after drop.
    pub(crate) leaks: usize,
}

/// Measure one successful Starlark load on an already-warmed `loader` under an active `dhat` profiler.
pub(crate) fn measure_loaded_success(
    loader: &impl BindingServicePort,
    label: &str,
    source: &str,
) -> Result<LoadAllocReport, String> {
    let before = HeapStats::get();
    let rules = run_source_load(loader, label, "rules/measured.star", source)
        .map_err(|error| format!("{label}: measured load failed: {error:?}"))?;
    let after = HeapStats::get();
    drop(rules);
    let post_drop = HeapStats::get();
    Ok(LoadAllocReport {
        total_blocks: after.total_blocks.saturating_sub(before.total_blocks),
        total_allocated: after.total_bytes.saturating_sub(before.total_bytes),
        peak_live: after.max_bytes,
        before_curr: before.curr_bytes,
        after_drop_curr: post_drop.curr_bytes,
    })
}

/// Measure one early-rejection bomb on an already-warmed `loader` under an active `dhat` profiler.
pub(crate) fn measure_early_rejection(
    loader: &impl BindingServicePort,
    label: &str,
    source: &str,
    expected_err: &str,
) -> LoadAllocReport {
    let before = HeapStats::get();
    let result = run_source_load(
        loader,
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
    LoadAllocReport {
        total_blocks: after.total_blocks.saturating_sub(before.total_blocks),
        total_allocated: after.total_bytes.saturating_sub(before.total_bytes),
        peak_live: after.max_bytes,
        before_curr: before.curr_bytes,
        after_drop_curr: post_drop.curr_bytes,
    }
}

/// Run one successful Starlark workload under its own isolated `dhat::Profiler` started after warmup.
pub(crate) fn run_isolated_success(label: &str, source: &str) -> Result<LoadAllocReport, String> {
    let loader = new_loader();
    warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let report = measure_loaded_success(&loader, label, source);
    drop(profiler);
    drop(loader);
    report
}

/// Run one early-rejection bomb under its own isolated `dhat::Profiler` started after warmup.
pub(crate) fn run_isolated_early_rejection(
    label: &str,
    source: &str,
    expected_err: &str,
) -> LoadAllocReport {
    let loader = new_loader();
    warmup_loader(&loader);
    let profiler = Profiler::builder().testing().build();
    let report = measure_early_rejection(&loader, label, source, expected_err);
    drop(profiler);
    drop(loader);
    report
}

/// Fold a single measured `LoadAllocReport` into an existing [`BombBatchSummary`].
pub(crate) fn merge_bomb_report(
    first: LoadAllocReport,
    mut rest: BombBatchSummary,
) -> BombBatchSummary {
    rest.worst_peak = rest.worst_peak.max(first.peak_live);
    rest.worst_blocks = rest.worst_blocks.max(first.total_blocks);
    rest.worst_bytes = rest.worst_bytes.max(first.total_allocated);
    if first.after_drop_curr > first.before_curr {
        rest.leaks = rest.leaks.saturating_add(1_usize);
    }
    rest
}

/// Run each early-rejection bomb in `cases` under its own isolated `dhat::Profiler` and return aggregate peaks.
pub(crate) fn run_isolated_bomb_batch(
    cases: &[(&str, &str)],
    expected_err: &str,
) -> BombBatchSummary {
    let mut summary = BombBatchSummary {
        worst_peak: 0_usize,
        worst_blocks: 0_u64,
        worst_bytes: 0_u64,
        leaks: 0_usize,
    };
    for &(label, src) in cases {
        let rep = run_isolated_early_rejection(label, src, expected_err);
        summary = merge_bomb_report(rep, summary);
    }
    summary
}

/// Starlark source with 1 arm owning 3,000 inline-test wrappers (passing control).
pub(crate) const WRAPPER_SINGLE_ARM_SRC: &str = r#"
t = [("fn", None, {"text": ["x"]})] * 3000
b = child("ident", through = t)
s = select.ast("fn").has(b)
QUERY = query([s] * 1)
"#;

/// Starlark source materializing 115 arms owning 3,000 inline-test wrappers (must reject early).
pub(crate) const WRAPPER_115_ARMS_SRC: &str = r#"
t = [("fn", None, {"text": ["x"]})] * 3000
b = child("ident", through = t)
s = select.ast("fn").has(b)
QUERY = query([s] * 115)
"#;

/// Starlark source exercising geometric `Vec` capacity boundary `N = 512` (accepted).
pub(crate) const GEOMETRIC_512_SRC: &str = r#"
m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_matches = [m] * 512)
QUERY = query(select.contents())
"#;

/// Starlark source crossing geometric `Vec` capacity doubling at `N = 513` (early reject).
pub(crate) const GEOMETRIC_513_SRC: &str = r#"
m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_matches = [m] * 513)
QUERY = query(select.contents())
"#;

/// Exact diagnostic string emitted when native allocation budget preflight rejects a query or call.
pub(crate) const ERR_NATIVE_BUDGET: &str =
    "query materialization exceeded native allocation budget";

/// Discriminating zero-arg DSL call where ONLY `ESTIMATE_ARGS_POINT` can return `ERR_NATIVE_BUDGET` (`observed == 1`).
pub(crate) const ESTIMATOR_REJECT_SRC: &str = r#"
x = "a" * 16384
select.contents([x] * 1200)
"#;

/// Early rejection bombs expected to stay under `6 MiB` total allocation.
pub(crate) const EARLY_6MB_BOMBS: [(&str, &str); 4] = [
    (
        "through_list",
        r#"t = ["x" * 16384] * 1500
QUERY = query(select.ast("fn").has(child("ident", through = t)))"#,
    ),
    (
        "through_dict",
        r#"t = ["x" * 16384] * 1500
QUERY = query(select.ast("fn").has(child("ident", through = [("paren", "expr", {"text": t})])))"#,
    ),
    (
        "line_inside",
        r#"t = ["x" * 16384] * 1500
QUERY = query(select.line(inside = t))"#,
    ),
    (
        "near_limit_through",
        r#"t = ["x" * 11133] * 1500
QUERY = query(select.ast("fn").has(parent("ident", through = t)))"#,
    ),
];

/// Early rejection glob bombs expected to stay under `10 MiB` total allocation.
pub(crate) const EARLY_10MB_BOMBS: [(&str, &str); 2] = [
    (
        "glob_path_matches_32",
        r#"m = not_(["x" * 16384] * 64)
g = select.glob("*.rs", path_matches = [m] * 32)
QUERY = query(g)"#,
    ),
    (
        "glob_vec_doubling_1025",
        r#"m = not_(["xxxxxxx"] * 1024)
g = select.glob("*.rs", path_matches = [m] * 1025)
QUERY = query(g)"#,
    ),
];

/// Round-13 whole-call mixed glob preflight bombs in both argument orders.
pub(crate) const MIXED_GLOB_ORDER_BOMBS: [(&str, &str); 4] = [
    (
        "exclude_then_module",
        r#"x = "x" * 11140
t = [x] * 1499
g = select.glob("*.rs", exclude = t, module = x)
QUERY = query(select.contents())"#,
    ),
    (
        "module_then_exclude",
        r#"x = "x" * 11140
t = [x] * 1499
g = select.glob("*.rs", module = x, exclude = t)
QUERY = query(select.contents())"#,
    ),
    (
        "matches_then_excludes",
        r#"m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_matches = [m] * 512, path_excludes = "x")
QUERY = query(select.contents())"#,
    ),
    (
        "excludes_then_matches",
        r#"m = not_(["x" * 16] * 1024)
g = select.glob("*.rs", path_excludes = "x", path_matches = [m] * 512)
QUERY = query(select.contents())"#,
    ),
];

/// Round-13 30,000-arm 4-node arena bomb (must reject in Phase-1 query preflight with `ERR_LOWER_NODES`).
pub(crate) const QUERY_30000_ARENA_BOMB_SRC: &str = r#"
s = select.ast("fn").child("*", through = ("fn", None, {"text": ["x"]})).child("*").child("*")
QUERY = query([s] * 30000)
"#;

/// Starlark source verifying O(1) `BranchMetaHandle` sharing across 500 `b.first()` clones.
pub(crate) const BRANCH_SHARE_SRC: &str = r#"
b = child("ident", through = ("x" * 16384, "field"))
xs = [b.first() for _ in range(500)]
QUERY = query(select.ast("fn").has(xs[0]))
"#;

/// Starlark source verifying O(1) `GlobScopeHandle` sharing across 500 `g.contents()` clones.
pub(crate) const GLOB_SHARE_SRC: &str = r#"
g = select.glob("*.rs", exclude = "x" * 16384)
xs = [g.contents() for _ in range(500)]
QUERY = query(xs[0])
"#;

/// Starlark source verifying 24 MiB streamed `path_matches` avoids double copying.
pub(crate) const GLOB_SINGLE_COPY_SRC: &str = r#"
m = not_(["x" * 16384] * 64)
g = select.glob("*.rs", path_matches = [m] * 24)
QUERY = query(select.contents()) if g != None else query(select.contents())
"#;

/// Starlark-only baseline evaluating `("x" * 6350000, None, {"text": ["x"] * 30000})` without calling `child(...)`.
pub(crate) const DIRECT_HUGE_BASE_SRC: &str = r#"x = ("x" * 6350000, None, {"text": ["x"] * 30000})
QUERY = query(select.contents())"#;

/// Round-13 branch seed-overhead and direct-tuple wrapper bombs (P1-3 + P2-1).
pub(crate) const BRANCH_WRAPPER_PREFLIGHT_BOMBS: [(&str, &str); 3] = [
    (
        "direct_tuple_seed_boundary",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 1338]
b = child("ident", through = ("fn", None, {"text": t}))"#,
    ),
    (
        "list_tuple_seed_boundary",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 1338]
b = child("ident", through = [("fn", None, {"text": t})])"#,
    ),
    (
        "direct_tuple_huge_kind_and_dict",
        r#"QUERY = query(select.contents())
b = child("ident", through = ("x" * 6350000, None, {"text": ["x"] * 30000}))"#,
    ),
];

/// Round-14 cross-file (`count_by`, `has`) and `flow_void` Phase-1 query preflight bombs.
pub(crate) const ROUND14_QUERY_CAP_BOMBS: [(&str, &str); 3] = [
    (
        "count_by_1200x100_is_only",
        r#"def _build():
    s = select.ast("fn")
    for _ in range(100):
        s = s.is_only()
    return query([s.count(1, by = "text")] * 1200)
QUERY = _build()"#,
    ),
    (
        "cross_has_100x500_is_only",
        r#"def _build():
    s = select.ast("fn")
    for _ in range(500):
        s = s.is_only()
    c = s.has(s, on = "text")
    return query([c] * 100)
QUERY = _build()"#,
    ),
    (
        "flow_void_3100x129",
        r#"def _build():
    s = select.ast("fn")
    for _ in range(129):
        s = s.flow_void()
    return query([s] * 3100)
QUERY = _build()"#,
    ),
];

/// Round-14 mixed `through` + inline `text` preflight bombs for branch starters and chained navigation.
pub(crate) const ROUND14_MIXED_THROUGH_PRED_BOMBS: [(&str, &str); 3] = [
    (
        "branch_direct_tuple_and_text",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 300]
b = child("ident", through = ("fn", None, {"text": t}), text = "x" * 300)"#,
    ),
    (
        "branch_list_tuple_and_text",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 300]
b = child("ident", through = [("fn", None, {"text": t})], text = "x" * 300)"#,
    ),
    (
        "chained_nav_direct_tuple_and_text",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 300]
s = select.ast("fn").child("ident", through = ("fn", None, {"text": t}), text = "x" * 300)"#,
    ),
];

/// All five string-list glob option preflight bombs (`["x" * 11140] * 1500`).
pub(crate) const GLOB_STR_OPT_BOMBS: [(&str, &str); 5] = [
    (
        "path_excludes",
        r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", path_excludes = t)
QUERY = query(select.contents())"#,
    ),
    (
        "path_prefixes",
        r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", path_prefixes = t)
QUERY = query(select.contents())"#,
    ),
    (
        "path_suffixes",
        r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", path_suffixes = t)
QUERY = query(select.contents())"#,
    ),
    (
        "exclude",
        r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", exclude = t)
QUERY = query(select.contents())"#,
    ),
    (
        "module",
        r#"t = ["x" * 11140] * 1500
g = select.glob("*.rs", module = t)
QUERY = query(select.contents())"#,
    ),
];

/// Round-15 Phase-1 node/cond cap bombs (`CheckAny` 30,000 affixes & variadic `.no` 4,100 branches).
pub(crate) const ROUND15_NODE_CAP_BOMBS: [(&str, &str); 2] = [
    (
        "check_any_starts_with_30000",
        r#"s = select.ast("fn", starts_with = ["x"] * 30000)
QUERY = query([s] * 10)"#,
    ),
    (
        "variadic_no_4100_branches",
        r#"s = select.ast("fn")
b = child("ident")
QUERY = query(s.no(*([b] * 4100)))"#,
    ),
];

/// Round-15 Phase-1 native byte-budget bombs (multi-key cross `on`, variadic `.has`, `through`+`starts_with`/`line`).
pub(crate) const ROUND15_BUDGET_BOMBS: [(&str, &str); 4] = [
    (
        "cross_has_30000_keys",
        r#"s = select.ast("fn")
c = s.has(s, on = ["text"] * 30000)
QUERY = query([c] * 10)"#,
    ),
    (
        "variadic_has_2048_heavy_conds",
        r#"s = select.ast("fn")
c = s.text.is_("x" * 16384)
QUERY = query(s.has(*([c] * 2048)))"#,
    ),
    (
        "through_plus_starts_with_list",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 100]
b = child("ident", through = ("fn", None, {"text": t}), starts_with = ["x", "y"])"#,
    ),
    (
        "through_plus_ordered_line",
        r#"QUERY = query(select.contents())
t = ["x" * 11130] * 1499 + ["x" * 1240]
b = child("ident", through = ("fn", None, {"text": t}), line = gt(1))"#,
    ),
];

/// Baseline allocating 6.35 MB Starlark string + 1,000-elem `through` list without calling `field(...)`.
pub(crate) const FIELD_DEFER_BASE_SRC: &str = r#"a = "a" * 6350000
t = ["x" * 11130] * 1000
QUERY = query(select.contents())"#;

/// Bomb calling `field(a, text = m)` — must reject inside `preflight_nav_args` BEFORE allocating 6.35 MB `StarAxis::Field`.
pub(crate) const FIELD_DEFER_BOMB_SRC: &str = r#"a = "a" * 6350000
t = ["x" * 11130] * 1000
QUERY = query(select.contents())
b = field(a, through = ("fn", None, {"text": t}))"#;

/// Round-16/18/19 Phase-1 preflight bombs (glob.ast/line, 3x2,048 conds, 4,096-node tuple `by`/`distinct`/`on`).
pub(crate) const ROUND16_EARLY_CAP_BOMBS: [(&str, &str); 6] = [
    (
        "glob_ast_14mb_and_5000_affix",
        r#"QUERY = query(select.glob("*.rs").ast(["x" * 10000] * 1400, starts_with = ["y"] * 5000))"#,
    ),
    (
        "select_line_14mb_and_5000_affix",
        r#"QUERY = query(select.line(inside = ["x" * 10000] * 1400, starts_with = ["y"] * 5000))"#,
    ),
    (
        "cumulative_affix_3x2048",
        r#"QUERY = query(select.ast("fn", starts_with = ["x"] * 2048, ends_with = ["x"] * 2048, matches = ["x"] * 2048))"#,
    ),
    (
        "by_tuple_4096_node_cap",
        r#"s = select.ast("fn")
QUERY = query(s.count(1, by = [("x" * 3000,) * 4096]))"#,
    ),
    (
        "count_by_distinct_tuple_4096",
        r#"s = select.ast("fn")
QUERY = query(s.count(1, by = [("x" * 3000,) * 4095], distinct = (1,) * 4096))"#,
    ),
    (
        "direct_on_tuple_4096",
        r#"s = select.ast("fn")
QUERY = query(s.has(s, on = (("x" * 3000,) * 4095, (1,) * 4096)))"#,
    ),
];

/// Round-20 Phase-1 `AttrProp::Bound` preflight bombs across `count(by, distinct)`, direct `on`, and graph `cycles`.
pub(crate) const ROUND20_BOUND_PROP_EARLY_BOMBS: [(&str, &str); 3] = [
    (
        "count_by_distinct_bound_prop",
        r#"s = select.ast("fn")
QUERY = query(s.count(1, by = [("x" * 3000,) * 4095], distinct = s.line_start))"#,
    ),
    (
        "direct_on_bound_prop",
        r#"s = select.ast("fn")
QUERY = query(s.has(s, on = (("x" * 3000,) * 4095, s.line_start)))"#,
    ),
    (
        "graph_endpoints_bound_prop",
        r#"s = select.ast("fn")
QUERY = query(s.cycles(from_ = ("x" * 3000,) * 4095, to = s.line_start))"#,
    ),
];

/// Round-16/17/18/20 truthful `AppliedPred`, `STEP_HANDLE_BYTES`, `keyed(g, g)`, and `TupleSet` modifier 32 MiB ceiling bombs.
pub(crate) const ROUND16_CEILING_BOMBS: [(&str, &str); 5] = [
    (
        "negated_affix_4096_x_100",
        r#"m = not_(["x"] * 4096)
xs = [select.ast("fn", starts_with = m) for _ in range(100)]
QUERY = query(xs[0])"#,
    ),
    (
        "variadic_no_4095_x_36",
        r#"s = select.ast("fn")
b = child("ident")
xs = [s.no(*([b] * 4095)) for _ in range(36)]
QUERY = query(xs[0])"#,
    ),
    (
        "negated_affix_4095_plus_text_x_100",
        r#"m = not_(["x"] * 4095)
xs = [select.ast("fn", starts_with = m, text = "x") for _ in range(100)]
QUERY = query(xs[0])"#,
    ),
    (
        "keyed_glob_70000",
        r#"g = select.glob("*")
xs = [keyed(g, g) for _ in range(70000)]
QUERY = query(xs[0])"#,
    ),
    (
        "tuple_set_modifier_16000_x_64",
        r#"s = select.ast("fn")
m = not_([["x"]] * 16000)
xs = [s.text.is_(m) for _ in range(64)]
QUERY = query(s)"#,
    ),
];
