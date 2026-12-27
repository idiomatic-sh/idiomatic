//! Exclusive per-thread profiling. Stage and point rows are two views of the
//! same time. Rule and operator rows are drill-downs, never additional time.
use cpu_time::ThreadTime;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use thread_local::ThreadLocal;

thread_local! {
    static THREAD_ALLOCS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// Record one heap allocation of `bytes` on the calling thread for exclusive span attribution.
///
/// Intended to be invoked from a global allocator wrapper in benchmark or profiling binaries.
#[inline]
pub fn record_thread_alloc(bytes: usize) {
    let added = u64::try_from(bytes).unwrap_or(u64::MAX);
    THREAD_ALLOCS.with(|cell| {
        let (count, total_bytes) = cell.get();
        cell.set((count.wrapping_add(1), total_bytes.wrapping_add(added)));
    });
}

/// Read the cumulative `(alloc_count, alloc_bytes)` recorded on the calling thread.
#[inline]
#[must_use]
pub fn thread_alloc_totals() -> (u64, u64) {
    THREAD_ALLOCS.with(Cell::get)
}

/// Disjoint stage names in report order.
pub const STAGES: [&str; 11] = [
    "parse_ms",
    "walk_ms",
    "projection_ms",
    "screen_ms",
    "semantic_ms",
    "bind_ms",
    "publish_ms",
    "other_ms",
    "compile_ms",
    "match_ms",
    "flow_ms",
];

/// Helper matching a dotted point suffix cleanly without triggering file-extension lints.
fn has_point_suffix(point: &str, suffixes: &[&str]) -> bool {
    point
        .rsplit_once('.')
        .is_some_and(|(_, tail)| suffixes.contains(&tail))
}

/// Classify legacy semantic/projection/parse point names.
fn classify_legacy_stage(point: &str) -> &'static str {
    if point.contains("projection")
        || point.contains("syntax_tree")
        || has_point_suffix(
            point,
            &[
                "build_arena",
                "attach_leaves",
                "write_tree",
                "write_module",
                "project",
            ],
        )
        || (point.contains("::outbound::syntax::") && point.contains(".project."))
    {
        "projection_ms"
    } else if has_point_suffix(
        point,
        &[
            "cfg",
            "pattern",
            "comments",
            "read_flow",
            "read_patterns",
            "module_scope",
            "declarations",
            "project_graph",
            "pattern_facts",
        ],
    ) || point.starts_with("ryo_language::project::")
        || point.contains(".project.")
        || point.contains("semantic")
        || point.ends_with(".walk.model")
        || (point.starts_with("language.fill.") && point != "language.fill.syntax_tree")
        || point.starts_with("language.project")
        || point.starts_with("cross_file.population.")
        || matches!(
            point,
            "execute.scan.fill"
                | "execute.facts.fill"
                | "execute.scan.named"
                | "execute.scan.project_tables"
        )
    {
        "semantic_ms"
    } else if point.ends_with(".walk.syntax")
        || point.contains("::outbound::syntax::")
        || point.contains(".parse")
        || point.starts_with("parse.")
        || point == "execute.scan.read_parse"
    {
        "parse_ms"
    } else if point.starts_with("tree.")
        || point.starts_with("language.")
        || point.starts_with("ryo_language::author::")
        || point.starts_with("ryo_tree::")
        || point.contains(".walk.")
        || point.starts_with("symbols.")
    {
        "projection_ms"
    } else if point.starts_with("cross_file.") || point.contains("bind") {
        "bind_ms"
    } else {
        "other_ms"
    }
}

/// Assign each point to one stage, including direct-walk and direct-match stages.
#[must_use]
pub fn classify_stage(point: &str) -> &'static str {
    if point.contains("::direct_walk::") || point.contains("::walk_runner::") {
        "walk_ms"
    } else if point.contains("::direct_match::concepts::compiler::") {
        "compile_ms"
    } else if point.contains("::direct_match::concepts::screener::") {
        "screen_ms"
    } else if point.contains("::direct_match::concepts::evaluator::") {
        "publish_ms"
    } else if point.contains("::direct_match::concepts::flow_reachability::") {
        "flow_ms"
    } else if point.contains("::direct_match::") && !point.ends_with(".publish") {
        "match_ms"
    } else if point.contains("publish")
        || point.contains(".locate")
        || point.starts_with("report.")
        || point.contains("::answers::")
        || point.contains("::report::")
    {
        "publish_ms"
    } else if point.starts_with("screen.")
        || point.contains("::screen")
        || point.contains("admission")
        || point.contains(".screen")
        || matches!(
            point,
            "execute.scan.contents" | "execute.scan.checks" | "execute.scan.demand"
        )
    {
        "screen_ms"
    } else if point.starts_with("execute.rule.")
        || point.starts_with("cross_file.evaluate.")
        || point.starts_with("operators.")
        || point.starts_with("ryo_operators::")
        || point.starts_with("ryo_plan::")
        || point.starts_with("ryo_ryoql::")
        || point.starts_with("ryo_programs::")
        || point.starts_with("execute.share.")
        || point.starts_with("store.tables.")
        || point.starts_with("table.")
        || matches!(point, "execute.scan.evaluation" | "execute.carry.gather")
    {
        "bind_ms"
    } else if point.contains("::syntax_tree::")
        && has_point_suffix(
            point,
            &[
                "semantic",
                "early_errors",
                "cfg",
                "flow",
                "comments",
                "fact",
                "tokens",
            ],
        )
    {
        "semantic_ms"
    } else if point.contains("::syntax_tree::")
        && has_point_suffix(
            point,
            &["parse", "lex", "build_green", "dialect", "storage"],
        )
    {
        "parse_ms"
    } else {
        classify_legacy_stage(point)
    }
}

/// Summed observations across completed roots on all participating threads.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Totals {
    /// Wall nanoseconds excluding direct children.
    pub self_wall_ns: u128,
    /// Calling thread CPU nanoseconds excluding direct children.
    pub self_cpu_ns: u128,
    /// Heap allocation count on the calling thread excluding direct children.
    pub self_alloc_count: u128,
    /// Heap bytes allocated on the calling thread excluding direct children.
    pub self_alloc_bytes: u128,
    /// Number of closed spans.
    pub calls: u64,
    /// Sum of reported `rows_out` counters.
    pub rows_out: u128,
}

impl Totals {
    fn add(&mut self, other: Self) {
        self.self_wall_ns += other.self_wall_ns;
        self.self_cpu_ns += other.self_cpu_ns;
        self.self_alloc_count += other.self_alloc_count;
        self.self_alloc_bytes += other.self_alloc_bytes;
        self.calls += other.calls;
        self.rows_out += other.rows_out;
    }
}

/// Stable ordered views of a completed profile.
#[derive(Debug, Default)]
pub struct Snapshot {
    /// All stages, including empty ones.
    pub stages: BTreeMap<&'static str, Totals>,
    /// Binding dispatch and direct rule work by canonical ordinal.
    pub rules: BTreeMap<u64, Totals>,
    /// Operator measurements keyed by phase and operator.
    pub operators: BTreeMap<&'static str, Totals>,
    /// Named measurements by original point and counter, including zero totals.
    pub counts: BTreeMap<(&'static str, &'static str), u128>,
    /// Every original point.
    pub points: BTreeMap<&'static str, Totals>,
}

fn millis(ns: u128) -> String {
    format!("{}.{:06}", ns / 1_000_000, ns % 1_000_000)
}

impl Snapshot {
    /// Identify likely inner-loop spans after merging all workers.
    pub fn hot_points(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.points
            .iter()
            .filter(|(_, t)| t.calls > 1_000_000)
            .map(|(&name, t)| (name, t.calls))
    }

    /// Write one corpus as tab-separated rows, optionally starting a new report.
    ///
    /// # Errors
    /// Returns write errors or invalid TSV fields.
    pub fn write_tsv(&self, mut out: impl Write, corpus: &str, header: bool) -> io::Result<()> {
        if self
            .counts
            .keys()
            .any(|(_, name)| name.contains(['\t', '\r', '\n']))
            || corpus.contains(['\t', '\r', '\n'])
            || self
                .points
                .keys()
                .any(|key| key.contains(['\t', '\r', '\n']))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid TSV field",
            ));
        }
        if header {
            writeln!(
                out,
                "corpus\tcategory\tname\tself_wall_ms\tself_cpu_ms\tcalls\trows_out\tcount_name\tcount_total"
            )?;
        }
        let mut row = |category: &str, name: &str, t: &Totals| {
            writeln!(
                out,
                "{corpus}\t{category}\t{name}\t{}\t{}\t{}\t{}\t\t",
                millis(t.self_wall_ns),
                millis(t.self_cpu_ns),
                t.calls,
                t.rows_out
            )
        };
        for (name, t) in &self.stages {
            row("stage", name, t)?;
        }
        for (ordinal, t) in &self.rules {
            row("rule", &ordinal.to_string(), t)?;
        }
        for (name, t) in &self.operators {
            row("operator", name, t)?;
        }
        for (name, t) in &self.points {
            row("point", name, t)?;
        }
        for ((point, name), total) in &self.counts {
            writeln!(out, "{corpus}\tcount\t{point}\t0\t0\t0\t0\t{name}\t{total}")?;
        }
        let mut alloc_rows = |category: &str, name: &str, t: &Totals| -> io::Result<()> {
            if t.self_alloc_count > 0 || t.self_alloc_bytes > 0 {
                writeln!(
                    out,
                    "{corpus}\t{category}\t{name}\t0\t0\t{}\t0\tself_alloc_count\t{}",
                    t.calls, t.self_alloc_count
                )?;
                writeln!(
                    out,
                    "{corpus}\t{category}\t{name}\t0\t0\t{}\t0\tself_alloc_bytes\t{}",
                    t.calls, t.self_alloc_bytes
                )?;
            }
            Ok(())
        };
        for (stage, t) in &self.stages {
            alloc_rows("alloc", stage, t)?;
        }
        for (ordinal, t) in &self.rules {
            alloc_rows("alloc_rule", &ordinal.to_string(), t)?;
        }
        for (name, t) in &self.operators {
            alloc_rows("alloc_operator", name, t)?;
        }
        for (point, t) in &self.points {
            alloc_rows("alloc_point", point, t)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Frame {
    child_wall_ns: u128,
    child_cpu_ns: u128,
    child_alloc_count: u128,
    child_alloc_bytes: u128,
    child_overhead_wall_ns: u128,
    child_overhead_cpu_ns: u128,
    // Only the binding and its rule-owned spans contribute to the rule view.
    rule: Totals,
}

#[derive(Default)]
struct ThreadStats {
    counts: HashMap<(&'static str, &'static str), u128>,
    points: HashMap<&'static str, Totals>,
    rules: HashMap<u64, Totals>,
}

#[derive(Default)]
struct Local {
    stack: Vec<Frame>,
    pending: ThreadStats,
    published: Arc<Mutex<ThreadStats>>,
    leaf_depth: usize,
    leaf_counter: u64,
    leaf_sampling: bool,
    leaf_scale: u128,
}

#[derive(Clone, Copy)]
struct LeafScale {
    self_scale: u128,
    parent_scale: u128,
    own_overhead_wall: u128,
    own_overhead_cpu: u128,
    is_outer_sampled: bool,
}

#[derive(Clone, Copy)]
struct SpanMetrics {
    wall: u128,
    cpu: u128,
    alloc_count: u128,
    alloc_bytes: u128,
}

impl Local {
    #[cfg(test)]
    fn finish(&mut self, point: &'static str, wall: u128, cpu: u128, counts: &[MeasurementCount]) {
        self.finish_with_allocs(
            point,
            SpanMetrics {
                wall,
                cpu,
                alloc_count: 0,
                alloc_bytes: 0,
            },
            counts,
        );
    }

    fn finish_with_allocs(
        &mut self,
        point: &'static str,
        metrics: SpanMetrics,
        counts: &[MeasurementCount],
    ) {
        self.finish_scaled(
            point,
            metrics,
            counts,
            LeafScale {
                self_scale: 1,
                parent_scale: 1,
                own_overhead_wall: 0,
                own_overhead_cpu: 0,
                is_outer_sampled: false,
            },
        );
    }

    fn finish_scaled(
        &mut self,
        point: &'static str,
        metrics: SpanMetrics,
        counts: &[MeasurementCount],
        scale: LeafScale,
    ) {
        let Some(mut frame) = self.stack.pop() else {
            return;
        };
        let self_wall_net = metrics
            .wall
            .saturating_sub(frame.child_wall_ns)
            .saturating_sub(scale.own_overhead_wall);
        let self_cpu_net = metrics
            .cpu
            .saturating_sub(frame.child_cpu_ns)
            .saturating_sub(scale.own_overhead_cpu);
        let self_alloc_count_net = metrics.alloc_count.saturating_sub(frame.child_alloc_count);
        let self_alloc_bytes_net = metrics.alloc_bytes.saturating_sub(frame.child_alloc_bytes);
        let mut span = Totals {
            self_wall_ns: self_wall_net.saturating_mul(scale.self_scale),
            self_cpu_ns: self_cpu_net.saturating_mul(scale.self_scale),
            self_alloc_count: self_alloc_count_net.saturating_mul(scale.self_scale),
            self_alloc_bytes: self_alloc_bytes_net.saturating_mul(scale.self_scale),
            calls: 1,
            rows_out: 0,
        };
        let mut ordinal = None;
        for count in counts {
            let name = <&str>::from(count.name);
            *self.pending.counts.entry((point, name)).or_default() +=
                u128::from(u64::from(count.value));
            match name {
                "rows_out" => {
                    span.rows_out += u128::from(u64::from(count.value));
                    // A program reports its final output after publication. Its
                    // result supersedes intermediate counts, even if it is zero.
                    frame.rule.rows_out = 0;
                }
                "rule_ordinal" => ordinal = Some(u64::from(count.value)),
                _ => {}
            }
        }
        self.pending.points.entry(point).or_default().add(span);
        if let Some(ordinal) = ordinal {
            frame.rule.add(span);
            frame.rule.calls = 1;
            self.pending
                .rules
                .entry(ordinal)
                .or_default()
                .add(frame.rule);
        } else if let Some(parent) = self.stack.last_mut()
            && (point.starts_with("execute.rule.") || point.starts_with("cross_file.evaluate."))
        {
            parent.rule.add(span);
            parent.rule.add(frame.rule);
        }
        let total_overhead_wall = frame
            .child_overhead_wall_ns
            .saturating_add(scale.own_overhead_wall);
        let total_overhead_cpu = frame
            .child_overhead_cpu_ns
            .saturating_add(scale.own_overhead_cpu);
        if let Some(parent) = self.stack.last_mut() {
            if scale.is_outer_sampled {
                let net_wall = metrics.wall.saturating_sub(total_overhead_wall);
                let net_cpu = metrics.cpu.saturating_sub(total_overhead_cpu);
                parent.child_wall_ns += net_wall
                    .saturating_mul(scale.parent_scale)
                    .saturating_add(total_overhead_wall);
                parent.child_cpu_ns += net_cpu
                    .saturating_mul(scale.parent_scale)
                    .saturating_add(total_overhead_cpu);
                parent.child_alloc_count += metrics.alloc_count.saturating_mul(scale.parent_scale);
                parent.child_alloc_bytes += metrics.alloc_bytes.saturating_mul(scale.parent_scale);
            } else if scale.parent_scale > 0 {
                parent.child_wall_ns += metrics.wall.saturating_mul(scale.parent_scale);
                parent.child_cpu_ns += metrics.cpu.saturating_mul(scale.parent_scale);
                parent.child_alloc_count += metrics.alloc_count.saturating_mul(scale.parent_scale);
                parent.child_alloc_bytes += metrics.alloc_bytes.saturating_mul(scale.parent_scale);
                parent.child_overhead_wall_ns += total_overhead_wall;
                parent.child_overhead_cpu_ns += total_overhead_cpu;
            }
        } else {
            let mut shared = self
                .published
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for (key, total) in self.pending.counts.drain() {
                *shared.counts.entry(key).or_default() += total;
            }
            for (name, total) in self.pending.points.drain() {
                shared.points.entry(name).or_default().add(total);
            }
            for (ordinal, total) in self.pending.rules.drain() {
                shared.rules.entry(ordinal).or_default().add(total);
            }
        }
    }

    fn record_unsampled_leaf(&mut self, point: &'static str, counts: &[MeasurementCount]) {
        let entry = self.pending.points.entry(point).or_default();
        entry.calls += 1;
        for count in counts {
            let name = <&str>::from(count.name);
            *self.pending.counts.entry((point, name)).or_default() +=
                u128::from(u64::from(count.value));
            if name == "rows_out" {
                entry.rows_out += u128::from(u64::from(count.value));
            }
        }
        if self.stack.is_empty() {
            let mut shared = self
                .published
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for (key, total) in self.pending.counts.drain() {
                *shared.counts.entry(key).or_default() += total;
            }
            for (name, total) in self.pending.points.drain() {
                shared.points.entry(name).or_default().add(total);
            }
        }
    }
}

/// A profile with unfinished or invalid spans cannot be exported.
#[derive(Debug, Eq, PartialEq)]
pub struct ExclusiveError {
    /// Number of threads with an open root span.
    pub open_roots: usize,
    /// Abandoned roots or invalid span closures in this invocation.
    pub abandoned_roots: usize,
}

impl fmt::Display for ExclusiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "incomplete exclusive profile ({} open roots, {} abandoned roots)",
            self.open_roots, self.abandoned_roots
        )
    }
}

impl std::error::Error for ExclusiveError {}

struct Registry {
    owner_id: u64,
    epoch: Instant,
    leaf_stride: u64,
    leaf_overhead_wall_ns: u128,
    leaf_overhead_cpu_ns: u128,
    open_roots: AtomicUsize,
    abandoned_roots: AtomicUsize,
    locals: ThreadLocal<RefCell<Local>>,
    threads: Mutex<Vec<Arc<Mutex<ThreadStats>>>>,
}

fn calibrate_clock_overhead() -> (u128, u128) {
    let mut walls = [0_u128; 16];
    let mut cpus = [0_u128; 16];
    for i in 0..16 {
        let mut w_acc = 0_u128;
        let mut c_acc = 0_u128;
        for _ in 0..64 {
            let w0 = Instant::now();
            let c0 = ThreadTime::now();
            let c1 = c0.try_elapsed().map_or(0, |d| d.as_nanos());
            let w1 = w0.elapsed().as_nanos();
            w_acc += w1;
            c_acc += c1;
        }
        walls[i] = w_acc / 64;
        cpus[i] = c_acc / 64;
    }
    walls.sort_unstable();
    cpus.sort_unstable();
    (walls[4], cpus[4])
}

impl Registry {
    fn with_leaf_stride(leaf_stride: u64) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let stride = leaf_stride.max(1);
        let (leaf_overhead_wall_ns, leaf_overhead_cpu_ns) = if stride > 1 {
            calibrate_clock_overhead()
        } else {
            (0, 0)
        };
        Self {
            owner_id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            epoch: Instant::now(),
            leaf_stride: stride,
            leaf_overhead_wall_ns,
            leaf_overhead_cpu_ns,
            open_roots: AtomicUsize::new(0),
            abandoned_roots: AtomicUsize::new(0),
            locals: ThreadLocal::new(),
            threads: Mutex::default(),
        }
    }
}

impl Default for Registry {
    fn default() -> Self {
        Self::with_leaf_stride(1)
    }
}

/// Clones share an invocation. Each thread owns its open stack and pending totals.
#[derive(Clone, Default)]
pub struct ExclusiveProfiler(Arc<Registry>);

impl ExclusiveProfiler {
    /// Construct a profiler that times one out of every `stride` outer `measure_leaf`
    /// subtrees (scaling its wall/CPU time by `stride`) while counting every call exactly.
    #[must_use]
    pub fn with_leaf_stride(stride: u64) -> Self {
        Self(Arc::new(Registry::with_leaf_stride(stride)))
    }
    fn local(&self) -> &RefCell<Local> {
        self.0.locals.get_or(|| {
            let local = Local::default();
            self.0
                .threads
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(local.published.clone());
            RefCell::new(local)
        })
    }

    /// Discard completed pre-pass setup spans before starting a timed pass.
    ///
    /// # Errors
    /// Rejects open roots or previously abandoned spans.
    pub fn reset(&self) -> Result<(), ExclusiveError> {
        let open_roots = self.0.open_roots.load(Ordering::Acquire);
        let abandoned_roots = self.0.abandoned_roots.load(Ordering::Acquire);
        if open_roots != 0 || abandoned_roots != 0 {
            return Err(ExclusiveError {
                open_roots,
                abandoned_roots,
            });
        }
        for thread in self
            .0
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
        {
            let mut stats = thread
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            stats.points.clear();
            stats.counts.clear();
            stats.rules.clear();
        }
        Ok(())
    }

    /// Collect completed root spans. Join workers before requesting a complete report.
    ///
    /// # Errors
    /// Rejects open roots and any invocation that abandoned spans.
    pub fn snapshot(&self) -> Result<Snapshot, ExclusiveError> {
        let open_roots = self.0.open_roots.load(Ordering::Acquire);
        let abandoned_roots = self.0.abandoned_roots.load(Ordering::Acquire);
        if open_roots != 0 || abandoned_roots != 0 {
            return Err(ExclusiveError {
                open_roots,
                abandoned_roots,
            });
        }
        let mut report = Snapshot::default();
        for stage in STAGES {
            report.stages.insert(stage, Totals::default());
        }
        for thread in self
            .0
            .threads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
        {
            let stats = thread
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for (&key, &amount) in &stats.counts {
                *report.counts.entry(key).or_default() += amount;
            }
            for (&point, &total) in &stats.points {
                report.points.entry(point).or_default().add(total);
                report
                    .stages
                    .entry(classify_stage(point))
                    .or_default()
                    .add(total);
                if point.starts_with("operators.kernel.") || point.starts_with("operators.prepare.")
                {
                    report.operators.entry(point).or_default().add(total);
                }
            }
            for (&ordinal, &total) in &stats.rules {
                report.rules.entry(ordinal).or_default().add(total);
            }
        }
        Ok(report)
    }
}

/// Thread-bound clocks for one open span.
///
/// ```compile_fail
/// fn send<T: Send>() {}
/// send::<idiomatic_instrumentation_exclusive::Start>();
/// ```
pub struct Start {
    thread_bound: PhantomData<*const ()>,
    owner_id: u64,
    point: &'static str,
    wall: Instant,
    cpu: ThreadTime,
    alloc_count: u64,
    alloc_bytes: u64,
    depth: usize,
}

struct Guard<'a> {
    profiler: &'a ExclusiveProfiler,
    start: Option<Start>,
    counts: &'a [MeasurementCount],
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.profiler.leave(start, self.counts);
        }
    }
}

struct LeafGuard<'a> {
    profiler: &'a ExclusiveProfiler,
    start: Option<Start>,
    outer_wall: Option<Instant>,
    outer_cpu: Option<ThreadTime>,
    counts: &'a [MeasurementCount],
    self_scale: u128,
    parent_scale: u128,
    is_outer_sampled: bool,
}

impl Drop for LeafGuard<'_> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            let abandon = || {
                self.profiler
                    .0
                    .abandoned_roots
                    .fetch_add(1, Ordering::Release);
            };
            let cpu = start.cpu.try_elapsed();
            let wall = start.wall.elapsed().as_nanos();
            let (end_alloc_count, end_alloc_bytes) = thread_alloc_totals();
            let alloc_count = u128::from(end_alloc_count.wrapping_sub(start.alloc_count));
            let alloc_bytes = u128::from(end_alloc_bytes.wrapping_sub(start.alloc_bytes));
            let nested = self.outer_wall.is_some();
            if let Ok(mut local) = self.profiler.local().try_borrow_mut() {
                local.leaf_depth = local.leaf_depth.saturating_sub(1);
                if local.leaf_depth == 0 {
                    local.leaf_sampling = false;
                    local.leaf_scale = 0;
                }
                if local.stack.len() == start.depth
                    && let Ok(cpu) = cpu
                {
                    local.finish_scaled(
                        start.point,
                        SpanMetrics {
                            wall,
                            cpu: cpu.as_nanos(),
                            alloc_count,
                            alloc_bytes,
                        },
                        self.counts,
                        LeafScale {
                            self_scale: self.self_scale,
                            parent_scale: if nested { 0 } else { self.parent_scale },
                            own_overhead_wall: self.profiler.0.leaf_overhead_wall_ns,
                            own_overhead_cpu: self.profiler.0.leaf_overhead_cpu_ns,
                            is_outer_sampled: self.is_outer_sampled,
                        },
                    );
                    if nested
                        && let (Some(ow), Some(oc)) = (self.outer_wall, self.outer_cpu)
                        && let Some(parent) = local.stack.last_mut()
                    {
                        let outer_cpu_ns = oc.try_elapsed().map_or(0, |d| d.as_nanos());
                        let outer_wall_ns = ow.elapsed().as_nanos();
                        parent.child_wall_ns += outer_wall_ns;
                        parent.child_cpu_ns += outer_cpu_ns;
                        parent.child_alloc_count += alloc_count;
                        parent.child_alloc_bytes += alloc_bytes;
                    }
                    if let Some(parent) = local.stack.last_mut() {
                        let (after_count, after_bytes) = thread_alloc_totals();
                        parent.child_alloc_count +=
                            u128::from(after_count.wrapping_sub(end_alloc_count));
                        parent.child_alloc_bytes +=
                            u128::from(after_bytes.wrapping_sub(end_alloc_bytes));
                    }
                } else {
                    abandon();
                    if local.stack.len() >= start.depth {
                        local.stack.truncate(start.depth - 1);
                    }
                    if local.stack.is_empty() {
                        local.pending = ThreadStats::default();
                    }
                }
                if local.stack.is_empty() {
                    self.profiler.0.open_roots.fetch_sub(1, Ordering::Release);
                }
            } else {
                abandon();
            }
        } else if let Ok(mut local) = self.profiler.local().try_borrow_mut() {
            local.leaf_depth = local.leaf_depth.saturating_sub(1);
            if local.leaf_depth == 0 {
                local.leaf_sampling = false;
                local.leaf_scale = 0;
            }
        }
    }
}

impl Instruments for ExclusiveProfiler {
    type Start = Start;

    fn enter(&self, point: PointName) -> Start {
        let (before_count, before_bytes) = thread_alloc_totals();
        let mut local = self.local().borrow_mut();
        if local.stack.is_empty() {
            self.0.open_roots.fetch_add(1, Ordering::AcqRel);
        }
        local.stack.push(Frame::default());
        let (alloc_count, alloc_bytes) = thread_alloc_totals();
        if let Some(parent) = local
            .stack
            .len()
            .checked_sub(2)
            .and_then(|idx| local.stack.get_mut(idx))
        {
            parent.child_alloc_count += u128::from(alloc_count.wrapping_sub(before_count));
            parent.child_alloc_bytes += u128::from(alloc_bytes.wrapping_sub(before_bytes));
        }
        Start {
            thread_bound: PhantomData,
            owner_id: self.0.owner_id,
            point: point.into(),
            depth: local.stack.len(),
            wall: Instant::now(),
            cpu: ThreadTime::now(),
            alloc_count,
            alloc_bytes,
        }
    }

    fn leave(&self, start: Start, counts: &[MeasurementCount]) {
        let abandon = || {
            self.0.abandoned_roots.fetch_add(1, Ordering::Release);
        };
        if start.owner_id != self.0.owner_id {
            abandon();
            return;
        }
        let cpu = start.cpu.try_elapsed();
        let wall = start.wall.elapsed().as_nanos();
        let (end_alloc_count, end_alloc_bytes) = thread_alloc_totals();
        let alloc_count = u128::from(end_alloc_count.wrapping_sub(start.alloc_count));
        let alloc_bytes = u128::from(end_alloc_bytes.wrapping_sub(start.alloc_bytes));
        let Ok(mut local) = self.local().try_borrow_mut() else {
            abandon();
            return;
        };
        if local.stack.len() < start.depth {
            abandon();
            return;
        }
        if let Ok(cpu) = cpu
            && local.stack.len() == start.depth
        {
            local.finish_with_allocs(
                start.point,
                SpanMetrics {
                    wall,
                    cpu: cpu.as_nanos(),
                    alloc_count,
                    alloc_bytes,
                },
                counts,
            );
            if let Some(parent) = local.stack.last_mut() {
                let (after_count, after_bytes) = thread_alloc_totals();
                parent.child_alloc_count += u128::from(after_count.wrapping_sub(end_alloc_count));
                parent.child_alloc_bytes += u128::from(after_bytes.wrapping_sub(end_alloc_bytes));
            }
        } else {
            // A panic can skip manual leaves inside a guarded span. Discard
            // that subtree on unwind and treat out-of-order exits identically.
            abandon();
            local.stack.truncate(start.depth - 1);
            if local.stack.is_empty() {
                local.pending = ThreadStats::default();
            }
        }
        if local.stack.is_empty() {
            self.0.open_roots.fetch_sub(1, Ordering::Release);
        }
    }

    fn measure_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        let _guard = Guard {
            profiler: self,
            start: Some(self.enter(point)),
            counts,
        };
        operation()
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure_leaf_with_counts(point, &[], operation)
    }

    fn measure_leaf_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        let stride = self.0.leaf_stride;
        if stride <= 1 {
            return self.measure_with_counts(point, counts, operation);
        }
        let (sample, self_scale, parent_scale, is_outer, outer_wall, outer_cpu) = {
            let mut local = self.local().borrow_mut();
            let is_outer = local.leaf_depth == 0;
            let (ow, oc) = if !is_outer && local.leaf_sampling {
                (Some(Instant::now()), Some(ThreadTime::now()))
            } else {
                (None, None)
            };
            if is_outer {
                let c = local.leaf_counter;
                local.leaf_counter = c.wrapping_add(1);
                let hit = c.is_multiple_of(stride);
                local.leaf_sampling = hit;
                local.leaf_scale = if hit { u128::from(stride) } else { 0 };
            }
            local.leaf_depth += 1;
            let s = local.leaf_sampling;
            let scale = local.leaf_scale;
            if !s {
                let (before_count, before_bytes) = thread_alloc_totals();
                local.record_unsampled_leaf(point.into(), counts);
                if let Some(parent) = local.stack.last_mut() {
                    let (after_count, after_bytes) = thread_alloc_totals();
                    parent.child_alloc_count += u128::from(after_count.wrapping_sub(before_count));
                    parent.child_alloc_bytes += u128::from(after_bytes.wrapping_sub(before_bytes));
                }
            }
            (s, scale, if is_outer { scale } else { 1 }, is_outer, ow, oc)
        };
        let start = sample.then(|| self.enter(point));
        let _guard = LeafGuard {
            profiler: self,
            start,
            outer_wall,
            outer_cpu,
            counts,
            self_scale,
            parent_scale,
            is_outer_sampled: sample && is_outer,
        };
        operation()
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}

    #[inline]
    fn now_ns(&self) -> u64 {
        u64::try_from(self.0.epoch.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::{ExclusiveProfiler, Frame, Local, STAGES, classify_stage};
    use instrumentation::{Instruments, MeasurementCount};

    #[test]
    fn direct_children_charge_their_full_interval_exactly_once() {
        let mut local = Local::default();
        local.stack.resize_with(3, Frame::default);
        local.finish("grandchild", 11, 5, &[]);
        local.finish("child", 50, 30, &[]);
        local.stack.push(Frame::default());
        local.finish("sibling", 20, 8, &[]);
        assert!(local.published.lock().unwrap().points.is_empty());
        local.finish("root", 100, 45, &[]);
        let shared = local.published.lock().unwrap();
        let points = &shared.points;
        assert_eq!(points["child"].self_wall_ns, 39);
        assert_eq!(points["child"].self_cpu_ns, 25);
        assert_eq!(points["root"].self_wall_ns, 30);
        assert_eq!(points["root"].self_cpu_ns, 7);
        assert_eq!(points.values().map(|t| t.self_wall_ns).sum::<u128>(), 100);
        assert_eq!(points.values().map(|t| t.self_cpu_ns).sum::<u128>(), 45);
    }

    #[test]
    fn completed_roots_are_isolated_and_unwind_closes_leaves() {
        let first = ExclusiveProfiler::default();
        let second = ExclusiveProfiler::default();
        let root = first.enter("root".into());
        second.measure("other".into(), || ());
        let elapsed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            first.measure_leaf("failed".into(), || panic!("operation failed"));
        }));
        assert!(elapsed.is_err());
        assert_eq!(first.snapshot().unwrap_err().open_roots, 1);
        assert_eq!(second.snapshot().unwrap().points.len(), 1);
        first.leave(root, &[]);
        let report = first.snapshot().unwrap();
        assert_eq!(report.points.len(), 2);
        assert_eq!(report.points["failed"].calls, 1);
    }

    #[test]
    fn unwind_abandons_manual_children_and_leaves_a_clean_stack() {
        let profiler = ExclusiveProfiler::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            profiler.measure_leaf_with_counts("leaf".into(), &[], || {
                let _manual = profiler.enter("manual".into());
                profiler.measure("nested".into(), || ());
                panic!("operation failed");
            });
        }));
        assert!(result.is_err());
        let error = profiler.snapshot().unwrap_err();
        assert_eq!((error.open_roots, error.abandoned_roots), (0, 1));
        profiler.measure("next".into(), || ());
        let local = profiler.local().borrow();
        assert!(local.stack.is_empty());
        let published = local.published.lock().unwrap();
        assert_eq!(published.points.len(), 1);
        assert_eq!(published.points["next"].calls, 1);
        assert_eq!(profiler.snapshot().unwrap_err(), error);
    }

    #[test]
    fn wrong_owner_and_out_of_order_tokens_cannot_publish_incomplete_profiles() {
        let first = ExclusiveProfiler::default();
        let second = ExclusiveProfiler::default();
        let root = second.enter("second".into());
        second.leave(first.enter("first".into()), &[]);
        assert_eq!(first.snapshot().unwrap_err().open_roots, 1);
        assert_eq!(second.snapshot().unwrap_err().open_roots, 1);
        second.leave(root, &[]);
        assert_eq!(second.snapshot().unwrap_err().abandoned_roots, 1);

        let profiler = ExclusiveProfiler::default();
        let outer = profiler.enter("outer".into());
        let inner = profiler.enter("inner".into());
        profiler.leave(outer, &[]);
        profiler.leave(inner, &[]);
        assert_eq!(profiler.snapshot().unwrap_err().open_roots, 0);
    }

    #[test]
    fn typescript_tree_passes_precede_the_syntax_parser_match() {
        let prefix = "ryo_typescript::outbound::syntax::adapters::oxc_parser::";
        for point in [
            "passes::arena::SyntaxOxcPassReader.build_arena",
            "passes::projection::SyntaxOxcWriterReader.attach_leaves",
            "passes::writer::SyntaxOxcWriterReader.write_tree",
            "adapter::Reader.project",
            "adapter::Reader.syntax_tree",
        ] {
            assert_eq!(classify_stage(&format!("{prefix}{point}")), "projection_ms");
        }
        for point in [
            "passes::flow.cfg",
            "passes::context.pattern",
            "passes::context.comments",
            "passes::flow::FlowOxcReader.project_graph",
            "passes::patterns::PatternsOxcReader.pattern_facts",
        ] {
            assert_eq!(classify_stage(&format!("{prefix}{point}")), "semantic_ms");
        }
        for point in [
            "adapter::SyntaxOxcParserAdapter.read",
            "adapter::Reader.parse",
        ] {
            assert_eq!(classify_stage(&format!("{prefix}{point}")), "parse_ms");
        }
        let py_prefix = "ryo_python::outbound::syntax::adapters::ruff_python_parser::";
        assert_eq!(
            classify_stage(&format!(
                "{py_prefix}passes::writer::RuffPasses.write_module"
            )),
            "projection_ms"
        );
        for point in [
            "passes::scopes::RuffPasses.module_scope",
            "passes::declaration::RuffPasses.declarations",
        ] {
            assert_eq!(
                classify_stage(&format!("{py_prefix}{point}")),
                "semantic_ms"
            );
        }
        for point in ["operators.kernel.project", "operators.prepare.project"] {
            assert_eq!(classify_stage(point), "bind_ms");
        }
    }

    #[test]
    fn reset_clears_completed_pre_pass_setup_spans() {
        let profiler = ExclusiveProfiler::default();
        profiler.measure("language.connection.register".into(), || {});
        assert_eq!(
            profiler.snapshot().unwrap().points["language.connection.register"].calls,
            1
        );
        profiler.reset().unwrap();
        assert!(profiler.snapshot().unwrap().points.is_empty());
        profiler.measure("execute.scan.read_parse".into(), || {});
        let report = profiler.snapshot().unwrap();
        assert!(!report.points.contains_key("language.connection.register"));
        assert_eq!(report.points["execute.scan.read_parse"].calls, 1);
    }

    #[test]
    fn public_spans_charge_one_root_interval() {
        let profiler = ExclusiveProfiler::default();
        let root = profiler.enter("root".into());
        let wall = root.wall;
        let cpu = root.cpu;
        let child = profiler.enter("child".into());
        let before = (wall.elapsed().as_nanos(), cpu.elapsed().as_nanos());
        profiler.leave(child, &[]);
        profiler.leave(root, &[]);
        let after = (wall.elapsed().as_nanos(), cpu.elapsed().as_nanos());
        let report = profiler.snapshot().unwrap();
        let points = &report.points;
        let charged_wall = points["root"].self_wall_ns + points["child"].self_wall_ns;
        let charged_cpu = points["root"].self_cpu_ns + points["child"].self_cpu_ns;
        assert!((before.0..=after.0).contains(&charged_wall));
        assert!((before.1..=after.1).contains(&charged_cpu));
    }

    #[test]
    fn named_counts_merge_across_workers_and_warn_only_above_limit() {
        let profiler = ExclusiveProfiler::default();
        let point = "ryo_engine::direct_walk::service.walk";
        std::thread::scope(|scope| {
            for amount in [2, 3] {
                let kit = &profiler;
                scope.spawn(move || {
                    kit.leave(
                        kit.enter(point.into()),
                        &[
                            MeasurementCount {
                                name: "tokens_delivered".into(),
                                value: amount.into(),
                            },
                            MeasurementCount {
                                name: "subtrees_skipped".into(),
                                value: 0.into(),
                            },
                        ],
                    );
                });
            }
        });
        let mut report = profiler.snapshot().unwrap();
        assert_eq!(report.stages["walk_ms"].calls, 2);
        assert_eq!(report.stages["parse_ms"].calls, 0);
        assert_eq!(report.counts[&(point, "tokens_delivered")], 5);
        let mut tsv = Vec::new();
        report.write_tsv(&mut tsv, "test", true).unwrap();
        let text = String::from_utf8(tsv).unwrap();
        assert!(text.contains("\ttokens_delivered\t5\n"));
        assert!(text.contains("\tsubtrees_skipped\t0\n"));
        report.points.get_mut(point).unwrap().calls = 1_000_000;
        assert_eq!(report.hot_points().count(), 0);
        report.points.get_mut(point).unwrap().calls += 1;
        assert_eq!(report.hot_points().next(), Some((point, 1_000_001)));
    }

    #[test]
    fn stages_partition_both_engine_vocabularies() {
        for (point, stage) in [
            "rust.walk.syntax",
            "ryo_engine::direct_walk::service",
            "tree.write.present",
            "screen.checks.exact",
            "python.walk.model",
            "operators.kernel.base",
            "cross_file.evaluate.publish",
            "unknown",
            "ryo_engine::direct_match::concepts::compiler::service",
            "ryo_engine::direct_match::service",
            "ryo_engine::direct_match::concepts::flow_reachability::service",
        ]
        .into_iter()
        .zip(STAGES)
        {
            assert_eq!(classify_stage(point), stage);
        }
        assert_eq!(classify_stage("engine.admission"), "screen_ms");
        assert_eq!(
            classify_stage("ryo_operators::direct_match::concepts::screener::service.literal"),
            "screen_ms"
        );
        assert_eq!(
            classify_stage("ryo_operators::direct_match::concepts::evaluator::service"),
            "publish_ms"
        );
        assert_eq!(classify_stage("ryo_ryoql::pattern::service"), "bind_ms");
        assert_eq!(
            classify_stage("ryo_ryoql::query_tokens::service"),
            "bind_ms"
        );
        assert_eq!(classify_stage("bind.run"), "bind_ms");
        assert_eq!(
            classify_stage("ryo_engine::shared_flow::service.publish"),
            "publish_ms"
        );
    }

    #[test]
    fn rule_output_is_the_program_result_without_adding_publication_again() {
        for rows in [0, 5] {
            let mut local = Local::default();
            local.stack.resize_with(4, Frame::default);
            let output = |value: u64| {
                [MeasurementCount {
                    name: "rows_out".into(),
                    value: value.into(),
                }]
            };
            local.finish("operators.kernel.base", 20, 10, &output(7));
            local.finish("cross_file.evaluate.publish", 35, 15, &output(5));
            local.finish("cross_file.evaluate.program", 40, 20, &output(rows));
            local.finish(
                "cross_file.evaluate.binding",
                50,
                25,
                &[MeasurementCount {
                    name: "rule_ordinal".into(),
                    value: 3.into(),
                }],
            );
            let stats = local.published.lock().unwrap();
            let rule = stats.rules[&3];
            assert_eq!(rule.calls, 1);
            assert_eq!(rule.rows_out, u128::from(rows));
            assert_eq!(rule.self_wall_ns, 30);
            assert_eq!(rule.self_cpu_ns, 15);
            assert_eq!(stats.points["cross_file.evaluate.publish"].rows_out, 5);
        }
    }

    #[test]
    fn workers_export_counted_leaves_in_stable_order() {
        let profiler = ExclusiveProfiler::default();
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    profiler.measure_leaf_with_counts(
                        "execute.rule.binding".into(),
                        &[MeasurementCount {
                            name: "rule_ordinal".into(),
                            value: 42.into(),
                        }],
                        || {
                            profiler.measure_with_counts(
                                "operators.kernel.base".into(),
                                &[MeasurementCount {
                                    name: "rows_out".into(),
                                    value: 5.into(),
                                }],
                                || {
                                    profiler.measure_leaf("tree.write.present".into(), || ());
                                },
                            );
                        },
                    );
                });
            }
        });
        let report = profiler.snapshot().unwrap();
        assert_eq!(report.rules[&42].calls, 3);
        assert_eq!(report.operators["operators.kernel.base"].rows_out, 15);
        assert_eq!(report.stages["projection_ms"].calls, 3);
        assert_eq!(
            report.stages.values().map(|t| t.self_wall_ns).sum::<u128>(),
            report.points.values().map(|t| t.self_wall_ns).sum::<u128>()
        );
        let mut first = Vec::new();
        let mut second = Vec::new();
        report.write_tsv(&mut first, "test", true).unwrap();
        profiler
            .snapshot()
            .unwrap()
            .write_tsv(&mut second, "test", true)
            .unwrap();
        assert_eq!(first, second);
        assert!(
            String::from_utf8(first)
                .unwrap()
                .contains("test\trule\t42\t")
        );
    }

    #[test]
    fn exclusive_allocations_subtract_children_and_export_in_tsv() {
        let profiler = ExclusiveProfiler::default();
        profiler.measure("ryo_engine::direct_walk::service.root".into(), || {
            super::record_thread_alloc(64);
            profiler.measure("rust.walk.syntax".into(), || {
                super::record_thread_alloc(256);
                super::record_thread_alloc(512);
            });
            super::record_thread_alloc(128);
        });
        let report = profiler.snapshot().unwrap();
        let root = report.points["ryo_engine::direct_walk::service.root"];
        let child = report.points["rust.walk.syntax"];
        assert_eq!(root.self_alloc_count, 2);
        assert_eq!(root.self_alloc_bytes, 192);
        assert_eq!(child.self_alloc_count, 2);
        assert_eq!(child.self_alloc_bytes, 768);
        assert_eq!(report.stages["walk_ms"].self_alloc_bytes, 192);
        assert_eq!(report.stages["parse_ms"].self_alloc_bytes, 768);
        let mut tsv = Vec::new();
        report.write_tsv(&mut tsv, "mem", true).unwrap();
        let text = String::from_utf8(tsv).unwrap();
        assert!(text.contains("mem\talloc\tparse_ms\t0\t0\t1\t0\tself_alloc_count\t2\n"));
        assert!(text.contains("mem\talloc\tparse_ms\t0\t0\t1\t0\tself_alloc_bytes\t768\n"));
        assert!(
            text.contains(
                "mem\talloc_point\trust.walk.syntax\t0\t0\t1\t0\tself_alloc_bytes\t768\n"
            )
        );
    }

    #[test]
    fn nested_and_sibling_allocations_conserve_exact_totals() {
        let profiler = ExclusiveProfiler::default();
        let (before_count, before_bytes) = super::thread_alloc_totals();
        profiler.measure("ryo_engine::direct_walk::service.root".into(), || {
            super::record_thread_alloc(10);
            profiler.measure("rust.walk.syntax".into(), || {
                super::record_thread_alloc(20);
                profiler.measure("operators.kernel.base".into(), || {
                    super::record_thread_alloc(30);
                    super::record_thread_alloc(40);
                });
                super::record_thread_alloc(50);
            });
            profiler.measure("tree.write.present".into(), || {
                super::record_thread_alloc(60);
            });
            super::record_thread_alloc(70);
        });
        let (after_count, after_bytes) = super::thread_alloc_totals();
        let expected_count = u128::from(after_count.wrapping_sub(before_count));
        let expected_bytes = u128::from(after_bytes.wrapping_sub(before_bytes));
        assert_eq!((expected_count, expected_bytes), (7, 280));

        let report = profiler.snapshot().unwrap();
        assert_eq!(
            (
                report.points["ryo_engine::direct_walk::service.root"].self_alloc_count,
                report.points["ryo_engine::direct_walk::service.root"].self_alloc_bytes,
            ),
            (2, 80)
        );
        assert_eq!(
            (
                report.points["rust.walk.syntax"].self_alloc_count,
                report.points["rust.walk.syntax"].self_alloc_bytes,
            ),
            (2, 70)
        );
        assert_eq!(
            (
                report.points["operators.kernel.base"].self_alloc_count,
                report.points["operators.kernel.base"].self_alloc_bytes,
            ),
            (2, 70)
        );
        assert_eq!(
            (
                report.points["tree.write.present"].self_alloc_count,
                report.points["tree.write.present"].self_alloc_bytes,
            ),
            (1, 60)
        );
        assert_eq!(
            report
                .points
                .values()
                .map(|t| t.self_alloc_count)
                .sum::<u128>(),
            expected_count
        );
        assert_eq!(
            report
                .points
                .values()
                .map(|t| t.self_alloc_bytes)
                .sum::<u128>(),
            expected_bytes
        );
        assert_eq!(
            report
                .stages
                .values()
                .map(|t| t.self_alloc_count)
                .sum::<u128>(),
            expected_count
        );
        assert_eq!(
            report
                .stages
                .values()
                .map(|t| t.self_alloc_bytes)
                .sum::<u128>(),
            expected_bytes
        );
        assert_eq!(
            (
                report.operators["operators.kernel.base"].self_alloc_count,
                report.operators["operators.kernel.base"].self_alloc_bytes,
            ),
            (2, 70)
        );
        let mut tsv = Vec::new();
        report.write_tsv(&mut tsv, "nested", true).unwrap();
        let text = String::from_utf8(tsv).unwrap();
        assert!(text.contains(
            "nested\talloc_operator\toperators.kernel.base\t0\t0\t1\t0\tself_alloc_count\t2\n"
        ));
        assert!(text.contains(
            "nested\talloc_operator\toperators.kernel.base\t0\t0\t1\t0\tself_alloc_bytes\t70\n"
        ));
    }

    #[test]
    fn nested_sampled_leaf_subtracts_child_allocations_from_parent() {
        let profiler = ExclusiveProfiler::with_leaf_stride(4);
        profiler.measure("ryo_engine::direct_walk::service.root".into(), || {
            super::record_thread_alloc(50);
            for _ in 0..4 {
                profiler.measure_leaf("ryo_engine::direct_match::service.outer".into(), || {
                    super::record_thread_alloc(100);
                    profiler.measure_leaf("rust.walk.syntax".into(), || {
                        super::record_thread_alloc(200);
                        super::record_thread_alloc(300);
                    });
                });
            }
        });
        let report = profiler.snapshot().unwrap();
        let root = report.points["ryo_engine::direct_walk::service.root"];
        let outer = report.points["ryo_engine::direct_match::service.outer"];
        let inner = report.points["rust.walk.syntax"];
        assert_eq!((root.self_alloc_count, root.self_alloc_bytes), (1, 50));
        assert_eq!((outer.self_alloc_count, outer.self_alloc_bytes), (4, 400));
        assert_eq!((inner.self_alloc_count, inner.self_alloc_bytes), (8, 2000));
        assert_eq!(
            report
                .points
                .values()
                .map(|t| t.self_alloc_count)
                .sum::<u128>(),
            13
        );
        assert_eq!(
            report
                .points
                .values()
                .map(|t| t.self_alloc_bytes)
                .sum::<u128>(),
            2450
        );
        assert_eq!(
            report
                .stages
                .values()
                .map(|t| t.self_alloc_bytes)
                .sum::<u128>(),
            2450
        );
    }

    #[test]
    fn worker_threads_isolate_and_merge_exclusive_allocations() {
        let profiler = ExclusiveProfiler::default();
        std::thread::scope(|scope| {
            for (parent_bytes, child_bytes) in [(100_usize, 400_usize), (250_usize, 750_usize)] {
                let kit = &profiler;
                scope.spawn(move || {
                    kit.measure_with_counts(
                        "execute.rule.binding".into(),
                        &[MeasurementCount {
                            name: "rule_ordinal".into(),
                            value: 7.into(),
                        }],
                        || {
                            super::record_thread_alloc(parent_bytes);
                            kit.measure("rust.walk.syntax".into(), || {
                                super::record_thread_alloc(child_bytes);
                            });
                        },
                    );
                });
            }
        });
        let report = profiler.snapshot().unwrap();
        assert_eq!(
            (
                report.points["execute.rule.binding"].self_alloc_count,
                report.points["execute.rule.binding"].self_alloc_bytes,
            ),
            (2, 350)
        );
        assert_eq!(
            (
                report.points["rust.walk.syntax"].self_alloc_count,
                report.points["rust.walk.syntax"].self_alloc_bytes,
            ),
            (2, 1150)
        );
        assert_eq!(
            (
                report.rules[&7].self_alloc_count,
                report.rules[&7].self_alloc_bytes,
            ),
            (2, 350)
        );
        assert_eq!(
            report
                .stages
                .values()
                .map(|t| t.self_alloc_bytes)
                .sum::<u128>(),
            1500
        );
        let mut tsv = Vec::new();
        report.write_tsv(&mut tsv, "mt", true).unwrap();
        let text = String::from_utf8(tsv).unwrap();
        assert!(text.contains("mt\talloc_rule\t7\t0\t0\t2\t0\tself_alloc_count\t2\n"));
        assert!(text.contains("mt\talloc_rule\t7\t0\t0\t2\t0\tself_alloc_bytes\t350\n"));

        profiler.reset().unwrap();
        let cleared = profiler.snapshot().unwrap();
        assert_eq!(
            cleared
                .stages
                .values()
                .map(|t| t.self_alloc_bytes)
                .sum::<u128>(),
            0
        );
    }
}
