//! Shared performance, laziness, and bounded-storage contract invariants for every
//! `SyntaxTreeProviderServicePort` implementation.

mod capabilities;
mod telemetry;
mod visitors;

pub use self::capabilities::check_deep_nesting_probe;
use self::telemetry::{ProbedObserver, STORAGE_REUSE_CYCLES, StructuralOnly, TelemetryObserver};
pub use self::telemetry::{ProviderTelemetryProbe, StorageTelemetry};
use self::visitors::{
    FullWalkConsumer, InterestSkipConsumer, MinimalRootConsumer, SkipRootConsumer, StaticNameProbe,
};
use super::interface::{SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _};
use crate::author::types::ByteSlice;
use crate::{Flag, NameText, SyntaxAcceptance, SyntaxProperty};
use std::time::{Duration, Instant};

/// Minimum target byte size for the large storage-reuse probe (~16 KiB).
const LARGE_FILE_MIN_BYTES: usize = 16_384_usize;
/// Minimum target byte size for the baseline `N` linearity probe (~4 KiB).
const LINEAR_BASE_MIN_BYTES: usize = 4_096_usize;
/// Scaling factor between baseline (`N`) and scaled (`4N`) linearity inputs.
const LINEAR_SCALE_FACTOR: usize = 4_usize;
/// Maximum acceptable wall-clock ratio between `4N` and `N` (linear is ~4x; quadratic is ~16x).
const MAX_WALL_RATIO: u32 = 11_u32;
/// Maximum acceptable wall-clock ratio between reused-storage tiny walk and fresh tiny walk.
const MAX_REUSE_WALL_RATIO: u32 = 6_u32;
/// Noise floor for tiny baseline durations in unoptimized debug builds.
const TIMING_FLOOR: Duration = Duration::from_millis(2_u64);
/// Number of measured iterations per size when estimating minimum wall time.
const TIMING_SAMPLES: usize = 3_usize;

/// Language-specific valid snippets supplied to [`check_provider_invariants`].
#[derive(Clone, Copy, Debug)]
pub struct ProviderContractSpec<'a> {
    /// Synthetic filename with a supported extension (for example `"sample.rs"`).
    pub file: &'a str,
    /// Tiny valid single-line source file used to verify bounded `Storage` reuse.
    pub tiny: &'a str,
    /// Prefix emitted once before repeated `unit` entries.
    pub prefix: &'a str,
    /// Single repeatable valid construct (ideally containing a comment and identifiers).
    pub unit: &'a str,
    /// Separator placed between adjacent repeated `unit` entries.
    pub separator: &'a str,
    /// Suffix emitted once after repeated `unit` entries.
    pub suffix: &'a str,
}

/// Compute unit repeat count covering at least `min_bytes` (minimum 16 copies).
fn repeat_count_for(spec: ProviderContractSpec<'_>, min_bytes: usize) -> usize {
    let stride = spec
        .unit
        .len()
        .saturating_add(spec.separator.len())
        .max(1_usize);
    min_bytes.div_ceil(stride).max(16_usize)
}

/// Build a valid repeated source document of `repeat` copies of `spec.unit`.
fn build_repeated(spec: ProviderContractSpec<'_>, repeat: usize) -> String {
    let stride = spec.unit.len().saturating_add(spec.separator.len());
    let est = spec
        .prefix
        .len()
        .saturating_add(spec.suffix.len())
        .saturating_add(stride.saturating_mul(repeat));
    let mut out = String::with_capacity(est);
    out.push_str(spec.prefix);
    for idx in 0_usize..repeat {
        if idx > 0_usize {
            out.push_str(spec.separator);
        }
        out.push_str(spec.unit);
    }
    out.push_str(spec.suffix);
    out
}

/// Stateful harness executing the Layer-2 provider invariants on a shared `P::Storage`.
struct ContractRunner<'a, P: SyntaxTreeProviderServicePort, O> {
    /// Provider under verification.
    provider: &'a P,
    /// Reusable provider storage exercised across lazy, reuse, and linearity checks.
    storage: P::Storage,
    /// Non-empty provider identity string.
    identity: String,
    /// Synthetic language fixture specification.
    spec: ProviderContractSpec<'a>,
    /// Whether `SyntaxProperty::StaticName` should be probed.
    probe_static_name: StaticNameProbe,
    /// Optional telemetry observer checking dormancy and retained capacity.
    observer: &'a O,
}

impl<'a, P, O> ContractRunner<'a, P, O>
where
    P: SyntaxTreeProviderServicePort,
    O: TelemetryObserver<P::Storage>,
{
    /// Validate static provider metadata and allocate its reusable storage.
    fn new(provider: &'a P, spec: ProviderContractSpec<'a>, observer: &'a O) -> Self {
        let identity = provider.provider_identity();
        assert!(!identity.is_empty(), "provider_identity must be non-empty");
        assert!(
            !provider.grammar().kinds.0.is_empty(),
            "provider {identity} grammar vocabulary must be non-empty"
        );
        let probe_static_name = match provider
            .capabilities()
            .supported_properties
            .support(SyntaxProperty::StaticName)
        {
            ryo_relations::description::types::PropertySupport::Supported => StaticNameProbe::Check,
            ryo_relations::description::types::PropertySupport::Unsupported => {
                StaticNameProbe::Skip
            }
        };
        let storage = provider.storage();
        Self {
            provider,
            storage,
            identity,
            spec,
            probe_static_name,
            observer,
        }
    }

    /// Run one full walk of `source` on `self.storage` and return `(consumer_metrics, elapsed)`.
    fn run_full_walk_timed(&mut self, source: &str) -> (FullWalkConsumer, Duration) {
        let mut consumer = FullWalkConsumer::new(source.len(), self.probe_static_name);
        let start = Instant::now();
        let status = P::Session::from((self.provider, &mut consumer, &mut self.storage)).open_tree(
            NameText::from(self.spec.file),
            ByteSlice::from(source.as_bytes()),
        );
        let elapsed = start.elapsed();
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "provider {} failed to open {}",
            self.identity,
            self.spec.file
        );
        (consumer, elapsed)
    }

    /// Run `SkipRootConsumer` `TIMING_SAMPLES` times and return `(last_observation, min_elapsed)`.
    fn measure_skip_root(&mut self, large_src: &str) -> (SkipRootConsumer, Duration) {
        let mut min_elapsed = Duration::MAX;
        let mut last_obs = SkipRootConsumer {
            enters: 0_usize,
            leaves: 0_usize,
            leaf_visits: 0_usize,
            entered_root_matches: Flag::Lowered,
        };
        for _ in 0_usize..TIMING_SAMPLES {
            let mut obs = SkipRootConsumer {
                enters: 0_usize,
                leaves: 0_usize,
                leaf_visits: 0_usize,
                entered_root_matches: Flag::Lowered,
            };
            let start = Instant::now();
            let status = P::Session::from((self.provider, &mut obs, &mut self.storage)).open_tree(
                NameText::from(self.spec.file),
                ByteSlice::from(large_src.as_bytes()),
            );
            min_elapsed = min_elapsed.min(start.elapsed());
            assert_eq!(
                status,
                Ok(SyntaxAcceptance::Accepted),
                "{} skip-root open failed",
                self.identity
            );
            last_obs = obs;
        }
        (last_obs, min_elapsed)
    }

    /// Run `InterestSkipConsumer` `TIMING_SAMPLES` times and return `min_elapsed`.
    fn measure_interest_skip(&mut self, large_src: &str) -> Duration {
        let mut min_elapsed = Duration::MAX;
        for _ in 0_usize..TIMING_SAMPLES {
            let mut obs = InterestSkipConsumer {
                enters: 0_usize,
                leaves: 0_usize,
                leaf_visits: 0_usize,
            };
            let start = Instant::now();
            let status = P::Session::from((self.provider, &mut obs, &mut self.storage)).open_tree(
                NameText::from(self.spec.file),
                ByteSlice::from(large_src.as_bytes()),
            );
            min_elapsed = min_elapsed.min(start.elapsed());
            assert_eq!(
                status,
                Ok(SyntaxAcceptance::Accepted),
                "{} interest-skip open failed",
                self.identity
            );
            assert_eq!(
                (obs.enters, obs.leaves, obs.leaf_visits),
                (0_usize, 0_usize, 0_usize),
                "provider {} ignored NodeInterest::SkipSubtree at root \
                 (enters={}, leaves={}, leaves_visited={})",
                self.identity,
                obs.enters,
                obs.leaves,
                obs.leaf_visits
            );
        }
        min_elapsed
    }

    /// Verify lazy `open_tree`, `WalkDecision::SkipSubtree` & `NodeInterest::SkipSubtree` pruning,
    /// and on-demand full walk on `Storage`.
    fn check_lazy_open(&mut self, large_src: &str) {
        let before_minimal = self.observer.mark(&self.storage);
        let mut min_minimal = Duration::MAX;
        for _ in 0_usize..TIMING_SAMPLES {
            let mut minimal = MinimalRootConsumer { runs: 0_usize };
            let start = Instant::now();
            let status = P::Session::from((self.provider, &mut minimal, &mut self.storage))
                .open_tree(
                    NameText::from(self.spec.file),
                    ByteSlice::from(large_src.as_bytes()),
                );
            min_minimal = min_minimal.min(start.elapsed());
            assert_eq!(
                status,
                Ok(SyntaxAcceptance::Accepted),
                "{} minimal open failed",
                self.identity
            );
            assert_eq!(
                minimal.runs, 1_usize,
                "{} minimal walk must run once",
                self.identity
            );
        }
        self.observer.assert_dormant(
            &self.identity,
            "minimal root open",
            before_minimal,
            &self.storage,
        );

        let before_skip = self.observer.mark(&self.storage);
        let (skip_root, min_skip_root) = self.measure_skip_root(large_src);
        self.observer.assert_dormant(
            &self.identity,
            "SkipRootVisitor walk",
            before_skip,
            &self.storage,
        );

        let before_interest = self.observer.mark(&self.storage);
        let min_interest_skip = self.measure_interest_skip(large_src);
        self.observer.assert_dormant(
            &self.identity,
            "InterestSkipVisitor walk",
            before_interest,
            &self.storage,
        );

        let before_full = self.observer.mark(&self.storage);
        let mut min_full = Duration::MAX;
        let mut on_demand = FullWalkConsumer::new(large_src.len(), self.probe_static_name);
        for _ in 0_usize..TIMING_SAMPLES {
            let (obs, elapsed) = self.run_full_walk_timed(large_src);
            min_full = min_full.min(elapsed);
            on_demand = obs;
        }
        self.observer
            .assert_materialized(&self.identity, before_full, &self.storage);

        assert!(
            on_demand.nodes >= 1_usize,
            "{} must visit root on demand",
            self.identity
        );
        assert_lazy_open_results(
            &self.identity,
            self.probe_static_name,
            &on_demand,
            &skip_root,
            (min_minimal, min_skip_root, min_interest_skip, min_full),
        );
    }

    /// Measure fresh-storage tiny-file baseline `(observation, min_elapsed)` over `TIMING_SAMPLES`.
    fn measure_fresh_tiny(&self) -> (FullWalkConsumer, Duration) {
        let mut fresh_storage = self.provider.storage();
        let mut fresh_tiny = FullWalkConsumer::new(self.spec.tiny.len(), self.probe_static_name);
        let mut min_fresh_tiny = Duration::MAX;
        for sample in 0_usize..TIMING_SAMPLES {
            let mut consumer = FullWalkConsumer::new(self.spec.tiny.len(), self.probe_static_name);
            let start = Instant::now();
            let status = P::Session::from((self.provider, &mut consumer, &mut fresh_storage))
                .open_tree(
                    NameText::from(self.spec.file),
                    ByteSlice::from(self.spec.tiny.as_bytes()),
                );
            let elapsed = start.elapsed();
            assert_eq!(
                status,
                Ok(SyntaxAcceptance::Accepted),
                "provider {} failed to open {}",
                self.identity,
                self.spec.file
            );
            min_fresh_tiny = min_fresh_tiny.min(elapsed);
            if sample == 0_usize {
                fresh_tiny = consumer;
            }
        }
        (fresh_tiny, min_fresh_tiny)
    }

    /// Verify reusing `Storage` across 3 `large -> tiny` cycles preserves exact facts, bounded
    /// retention, and non-growing cycle latency.
    fn check_bounded_storage_reuse(&mut self, large_src: &str) {
        let (fresh_tiny, min_fresh_tiny) = self.measure_fresh_tiny();

        let tiny_len = u32::try_from(self.spec.tiny.len()).unwrap_or(u32::MAX);
        let mut min_reused_tiny = Duration::MAX;
        let mut min_large = Duration::MAX;
        let mut tiny_durs = [Duration::ZERO; STORAGE_REUSE_CYCLES];
        let mut retained_after_tiny = [0_usize; STORAGE_REUSE_CYCLES];

        let (first_large, first_large_dur) = self.run_full_walk_timed(large_src);
        let (first_tiny, first_tiny_dur) = self.run_full_walk_timed(self.spec.tiny);
        min_large = min_large.min(first_large_dur);
        min_reused_tiny = min_reused_tiny.min(first_tiny_dur);
        tiny_durs[0_usize] = first_tiny_dur;
        retained_after_tiny[0_usize] =
            self.observer
                .sample_tiny_retained(&self.identity, 0_usize, &self.storage);
        assert!(
            first_tiny.nodes < first_large.nodes,
            "{} tiny reuse >= large nodes",
            self.identity
        );
        assert!(
            u32::from(first_tiny.root_span.end) <= tiny_len,
            "{} leaked stale root span",
            self.identity
        );
        assert_walk_matches(
            &self.identity,
            "reused Storage",
            "fresh Storage",
            &first_tiny,
            &fresh_tiny,
        );

        for (cycle, (dur_slot, ret_slot)) in tiny_durs
            .iter_mut()
            .zip(retained_after_tiny.iter_mut())
            .enumerate()
            .skip(1_usize)
        {
            let (large_obs, large_dur) = self.run_full_walk_timed(large_src);
            assert_walk_matches(
                &self.identity,
                "repeated large Storage",
                "first large Storage",
                &large_obs,
                &first_large,
            );
            let (tiny_obs, tiny_dur) = self.run_full_walk_timed(self.spec.tiny);
            min_large = min_large.min(large_dur);
            min_reused_tiny = min_reused_tiny.min(tiny_dur);
            *dur_slot = tiny_dur;
            *ret_slot = self
                .observer
                .sample_tiny_retained(&self.identity, cycle, &self.storage);
            assert!(
                tiny_obs.nodes < large_obs.nodes,
                "{} tiny reuse >= large nodes",
                self.identity
            );
            assert!(
                u32::from(tiny_obs.root_span.end) <= tiny_len,
                "{} leaked stale root span",
                self.identity
            );
            assert_walk_matches(
                &self.identity,
                "reused Storage",
                "fresh Storage",
                &tiny_obs,
                &fresh_tiny,
            );
        }

        self.observer
            .assert_retained_non_monotonic(&self.identity, retained_after_tiny);
        let reuse_budget = min_fresh_tiny
            .max(TIMING_FLOOR)
            .saturating_mul(MAX_REUSE_WALL_RATIO);
        assert!(
            min_reused_tiny <= reuse_budget,
            "{} post-large tiny reuse ({min_reused_tiny:?}) exceeded {reuse_budget:?} \
             (fresh={min_fresh_tiny:?}, large={min_large:?})",
            self.identity
        );
        let final_tiny_budget = tiny_durs[0_usize]
            .max(min_fresh_tiny)
            .max(TIMING_FLOOR)
            .saturating_mul(MAX_REUSE_WALL_RATIO);
        let final_tiny = tiny_durs[STORAGE_REUSE_CYCLES - 1_usize];
        assert!(
            final_tiny <= final_tiny_budget,
            "{} final cycle tiny reuse ({final_tiny:?}) grew beyond budget ({final_tiny_budget:?}, cycles={tiny_durs:?})",
            self.identity
        );
    }

    /// Verify strict `O(N)` scaling of node, token, fact, and comment counts plus sub-quadratic wall time.
    fn check_linearity(&mut self) {
        let base_reps = repeat_count_for(self.spec, LINEAR_BASE_MIN_BYTES);
        let small_src = build_repeated(self.spec, base_reps);
        let quad_src = build_repeated(self.spec, base_reps.saturating_mul(LINEAR_SCALE_FACTOR));
        let (small_obs, mut min_small) = self.run_full_walk_timed(&small_src);
        let (quad_obs, mut min_quad) = self.run_full_walk_timed(&quad_src);

        assert_linear_counts(
            &self.identity,
            &small_obs,
            &quad_obs,
            self.probe_static_name,
        );

        for _ in 1_usize..TIMING_SAMPLES {
            let (_, dur_s) = self.run_full_walk_timed(&small_src);
            let (_, dur_q) = self.run_full_walk_timed(&quad_src);
            min_small = min_small.min(dur_s);
            min_quad = min_quad.min(dur_q);
        }
        let budget = min_small.max(TIMING_FLOOR).saturating_mul(MAX_WALL_RATIO);
        assert!(
            min_quad <= budget,
            "{} 4N time {min_quad:?} exceeded budget {budget:?} (N={min_small:?})",
            self.identity
        );
    }
}

/// Assert root-skip semantics, timing budgets, and `StaticName` probe hits for lazy open checks.
fn assert_lazy_open_results(
    identity: &str,
    probe_static_name: StaticNameProbe,
    on_demand: &FullWalkConsumer,
    skip_root: &SkipRootConsumer,
    timings: (Duration, Duration, Duration, Duration),
) {
    let (min_minimal, min_skip_root, min_interest_skip, min_full) = timings;
    if on_demand.nodes > 1_usize {
        assert_eq!(
            (skip_root.enters, skip_root.leaves),
            (1_usize, 0_usize),
            "provider {identity} ignored WalkDecision::SkipSubtree at root (enters={}, leaves={})",
            skip_root.enters,
            skip_root.leaves
        );
        assert_eq!(
            skip_root.entered_root_matches,
            Flag::Raised,
            "provider {identity} SkipRootVisitor did not enter tree.root() first"
        );
        assert_eq!(
            skip_root.leaf_visits, 0_usize,
            "provider {identity} descended into {} leaves despite WalkDecision::SkipSubtree at root",
            skip_root.leaf_visits
        );
    }
    let lazy_budget = min_full.saturating_add(TIMING_FLOOR).saturating_mul(2_u32);
    assert!(
        min_minimal <= lazy_budget,
        "{identity} minimal open ({min_minimal:?}) exceeded budget ({lazy_budget:?}, full={min_full:?})"
    );
    assert!(
        min_skip_root <= lazy_budget,
        "{identity} skip-root open ({min_skip_root:?}) exceeded budget ({lazy_budget:?}, full={min_full:?})"
    );
    assert!(
        min_interest_skip <= lazy_budget,
        "{identity} interest-skip open ({min_interest_skip:?}) exceeded budget ({lazy_budget:?}, full={min_full:?})"
    );
    if probe_static_name == StaticNameProbe::Check {
        assert!(
            on_demand.static_name_hits > 0_usize && on_demand.name_bytes > 0_usize,
            "{identity} advertises StaticName but returned zero non-empty StaticName bytes"
        );
    }
}

/// Assert two full-walk observations of the same input agree on every metric and digest.
fn assert_walk_matches(
    identity: &str,
    label: &str,
    expected_label: &str,
    observed: &FullWalkConsumer,
    expected: &FullWalkConsumer,
) {
    assert_eq!(
        observed.nodes, expected.nodes,
        "provider {identity} {label} node count disagreed with {expected_label}"
    );
    assert_eq!(
        (observed.tokens, observed.comments, observed.root_span),
        (expected.tokens, expected.comments, expected.root_span),
        "{identity} {label} tokens/comments/root disagreed with {expected_label}"
    );
    assert_eq!(
        (
            observed.static_name_hits,
            observed.name_bytes,
            observed.facts_hash
        ),
        (
            expected.static_name_hits,
            expected.name_bytes,
            expected.facts_hash
        ),
        "{identity} {label} fact digest disagreed with {expected_label}"
    );
    assert_eq!(
        (observed.enters, observed.leaves),
        (expected.enters, expected.leaves),
        "{identity} {label} enter/leave counts disagreed with {expected_label}"
    );
}

/// Assert strict `O(N)` scaling of node, token, visit, comment, and fact counts between `N` and `4N`.
fn assert_linear_counts(
    identity: &str,
    small_obs: &FullWalkConsumer,
    quad_obs: &FullWalkConsumer,
    probe_static_name: StaticNameProbe,
) {
    assert!(
        quad_obs.nodes >= small_obs.nodes.saturating_mul(2_usize),
        "{identity} 4N nodes did not scale: N={}, 4N={}",
        small_obs.nodes,
        quad_obs.nodes
    );
    assert!(
        quad_obs.nodes
            <= small_obs
                .nodes
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "{identity} superlinear AST nodes: N={}, 4N={}",
        small_obs.nodes,
        quad_obs.nodes
    );
    if small_obs.tokens > 0_usize {
        assert!(
            quad_obs.tokens >= small_obs.tokens.saturating_mul(2_usize),
            "{identity} 4N tokens did not scale: N={}, 4N={}",
            small_obs.tokens,
            quad_obs.tokens
        );
    }
    assert!(
        quad_obs.tokens
            <= small_obs
                .tokens
                .saturating_mul(5_usize)
                .saturating_add(32_usize),
        "{identity} superlinear tokens: N={}, 4N={}",
        small_obs.tokens,
        quad_obs.tokens
    );
    assert!(
        quad_obs.enters
            <= small_obs
                .enters
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "{identity} superlinear preorder enter visits: N={}, 4N={}",
        small_obs.enters,
        quad_obs.enters
    );
    assert!(
        quad_obs.comments
            <= small_obs
                .comments
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "{identity} superlinear comments: N={}, 4N={}",
        small_obs.comments,
        quad_obs.comments
    );
    if probe_static_name == StaticNameProbe::Check && small_obs.static_name_hits > 0_usize {
        assert!(
            quad_obs.static_name_hits >= small_obs.static_name_hits.saturating_mul(2_usize),
            "{identity} 4N StaticName hits did not scale: N={}, 4N={}",
            small_obs.static_name_hits,
            quad_obs.static_name_hits
        );
        assert!(
            quad_obs.static_name_hits
                <= small_obs
                    .static_name_hits
                    .saturating_mul(5_usize)
                    .saturating_add(16_usize),
            "{identity} superlinear StaticName hits: N={}, 4N={}",
            small_obs.static_name_hits,
            quad_obs.static_name_hits
        );
        assert!(
            quad_obs.name_bytes
                <= small_obs
                    .name_bytes
                    .saturating_mul(5_usize)
                    .saturating_add(64_usize),
            "{identity} superlinear StaticName bytes: N={}, 4N={}",
            small_obs.name_bytes,
            quad_obs.name_bytes
        );
    }
}

/// Enforce the shared Layer-2 provider invariants on any [`SyntaxTreeProviderServicePort`]:
///
/// 1. **Lazy `open_tree`, `WalkDecision::SkipSubtree`, and `NodeInterest::SkipSubtree`:** Minimal
///    root-only open, root-skip preorder (strictly 1 node — the root only), and interest-skip
///    preorder (strictly 0 nodes) avoid full-tree work while on-demand full walks materialize nodes,
///    tokens, comments, and facts.
/// 2. **Bounded `Storage` reuse:** Repeated large (>= 16 KiB) -> tiny cycles on the same `Storage`
///    produce exact deterministic facts on both tiny and large files and keep post-large tiny walk
///    time bounded without monotonic growth across cycles.
/// 3. **Linearity (`N` vs `4N`):** Full `open_tree` + preorder walk + `with_fact_bytes` +
///    `tokens` + `comments` scales strictly `O(N)` in nodes, tokens, facts, and comments and
///    sub-quadratically in wall time.
///
/// # Panics
/// Panics if the provider violates any of the laziness, bounded storage reuse, span validity,
/// or linearity invariants above.
pub fn check_provider_invariants<P>(provider: &P, spec: ProviderContractSpec<'_>)
where
    P: SyntaxTreeProviderServicePort,
{
    let large_src = build_repeated(spec, repeat_count_for(spec, LARGE_FILE_MIN_BYTES));
    let mut runner = ContractRunner::new(provider, spec, &StructuralOnly);
    runner.check_lazy_open(&large_src);
    runner.check_bounded_storage_reuse(&large_src);
    runner.check_linearity();
    capabilities::check_capability_consistency(
        runner.provider,
        &runner.identity,
        runner.spec,
        &mut runner.storage,
    );
}

/// Enforce all [`check_provider_invariants`] checks PLUS deterministic structural laziness and
/// bounded retained-capacity assertions observed through a safe [`ProviderTelemetryProbe`].
///
/// # Panics
/// Panics if any structural, laziness, retained-capacity, or linearity invariant is violated.
pub fn check_provider_invariants_with_probe<P, T>(
    provider: &P,
    spec: ProviderContractSpec<'_>,
    probe: &T,
) where
    P: SyntaxTreeProviderServicePort,
    T: ProviderTelemetryProbe<P::Storage>,
{
    let observer = ProbedObserver(probe);
    let large_src = build_repeated(spec, repeat_count_for(spec, LARGE_FILE_MIN_BYTES));
    let mut runner = ContractRunner::new(provider, spec, &observer);
    runner.check_lazy_open(&large_src);
    runner.check_bounded_storage_reuse(&large_src);
    runner.check_linearity();
    capabilities::check_capability_consistency(
        runner.provider,
        &runner.identity,
        runner.spec,
        &mut runner.storage,
    );
}

#[cfg(test)]
#[path = "contract_test.rs"]
mod tests;

#[cfg(test)]
mod capabilities_test;

#[cfg(test)]
mod probe_test;
