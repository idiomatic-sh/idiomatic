//! Shared performance, laziness, and bounded-storage contract invariants for every
//! `SyntaxTreeProviderServicePort` implementation.

mod telemetry;
mod visitors;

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

/// Run one full walk of `source` on `storage` and return `(consumer_metrics, elapsed)`.
fn run_full_walk_timed<P>(
    provider: &P,
    storage: &mut P::Storage,
    file: &str,
    source: &str,
    probe_static_name: StaticNameProbe,
) -> (FullWalkConsumer, Duration)
where
    P: SyntaxTreeProviderServicePort,
{
    let mut consumer = FullWalkConsumer::new(source.len(), probe_static_name);
    let start = Instant::now();
    let status = P::Session::from((provider, &mut consumer, storage))
        .open_tree(NameText::from(file), ByteSlice::from(source.as_bytes()));
    let elapsed = start.elapsed();
    assert_eq!(
        status,
        Ok(SyntaxAcceptance::Accepted),
        "provider {} failed to open {file}",
        provider.provider_identity()
    );
    (consumer, elapsed)
}

/// Run `SkipRootConsumer` `TIMING_SAMPLES` times and return `(last_observation, min_elapsed)`.
fn measure_skip_root<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    file: &str,
    large_src: &str,
) -> (SkipRootConsumer, Duration)
where
    P: SyntaxTreeProviderServicePort,
{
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
        let status = P::Session::from((provider, &mut obs, storage))
            .open_tree(NameText::from(file), ByteSlice::from(large_src.as_bytes()));
        min_elapsed = min_elapsed.min(start.elapsed());
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "{identity} skip-root open failed"
        );
        last_obs = obs;
    }
    (last_obs, min_elapsed)
}

/// Run `InterestSkipConsumer` `TIMING_SAMPLES` times and return `min_elapsed`.
fn measure_interest_skip<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    file: &str,
    large_src: &str,
) -> Duration
where
    P: SyntaxTreeProviderServicePort,
{
    let mut min_elapsed = Duration::MAX;
    for _ in 0_usize..TIMING_SAMPLES {
        let mut obs = InterestSkipConsumer {
            enters: 0_usize,
            leaves: 0_usize,
            leaf_visits: 0_usize,
        };
        let start = Instant::now();
        let status = P::Session::from((provider, &mut obs, storage))
            .open_tree(NameText::from(file), ByteSlice::from(large_src.as_bytes()));
        min_elapsed = min_elapsed.min(start.elapsed());
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "{identity} interest-skip open failed"
        );
        assert_eq!(
            (obs.enters, obs.leaves, obs.leaf_visits),
            (0_usize, 0_usize, 0_usize),
            "provider {identity} ignored NodeInterest::SkipSubtree at root \
             (enters={}, leaves={}, leaves_visited={})",
            obs.enters,
            obs.leaves,
            obs.leaf_visits
        );
    }
    min_elapsed
}

/// Verify lazy `open_tree`, `WalkDecision::SkipSubtree` & `NodeInterest::SkipSubtree` pruning,
/// and on-demand full walk on `Storage`.
fn check_lazy_open<P, O>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    file: &str,
    large_src: &str,
    probe_static_name: StaticNameProbe,
    observer: &O,
) where
    P: SyntaxTreeProviderServicePort,
    O: TelemetryObserver<P::Storage>,
{
    let before_minimal = observer.mark(storage);
    let mut min_minimal = Duration::MAX;
    for _ in 0_usize..TIMING_SAMPLES {
        let mut minimal = MinimalRootConsumer { runs: 0_usize };
        let start = Instant::now();
        let status = P::Session::from((provider, &mut minimal, storage))
            .open_tree(NameText::from(file), ByteSlice::from(large_src.as_bytes()));
        min_minimal = min_minimal.min(start.elapsed());
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "{identity} minimal open failed"
        );
        assert_eq!(
            minimal.runs, 1_usize,
            "{identity} minimal walk must run once"
        );
    }
    observer.assert_dormant(identity, "minimal root open", before_minimal, storage);

    let before_skip = observer.mark(storage);
    let (skip_root, min_skip_root) =
        measure_skip_root(provider, storage, identity, file, large_src);
    observer.assert_dormant(identity, "SkipRootVisitor walk", before_skip, storage);

    let before_interest = observer.mark(storage);
    let min_interest_skip = measure_interest_skip(provider, storage, identity, file, large_src);
    observer.assert_dormant(
        identity,
        "InterestSkipVisitor walk",
        before_interest,
        storage,
    );

    let before_full = observer.mark(storage);
    let mut min_full = Duration::MAX;
    let mut on_demand = FullWalkConsumer::new(large_src.len(), probe_static_name);
    for _ in 0_usize..TIMING_SAMPLES {
        let (obs, elapsed) =
            run_full_walk_timed(provider, storage, file, large_src, probe_static_name);
        min_full = min_full.min(elapsed);
        on_demand = obs;
    }
    observer.assert_materialized(identity, before_full, storage);

    assert!(
        on_demand.nodes >= 1_usize,
        "{identity} must visit root on demand"
    );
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

/// Measure fresh-storage tiny-file baseline `(observation, min_elapsed)` over `TIMING_SAMPLES`.
fn measure_fresh_tiny<P>(
    provider: &P,
    spec: ProviderContractSpec<'_>,
    probe_static_name: StaticNameProbe,
) -> (FullWalkConsumer, Duration)
where
    P: SyntaxTreeProviderServicePort,
{
    let mut fresh_storage = provider.storage();
    let (fresh_tiny, mut min_fresh_tiny) = run_full_walk_timed(
        provider,
        &mut fresh_storage,
        spec.file,
        spec.tiny,
        probe_static_name,
    );
    for _ in 1_usize..TIMING_SAMPLES {
        let (_, dur) = run_full_walk_timed(
            provider,
            &mut fresh_storage,
            spec.file,
            spec.tiny,
            probe_static_name,
        );
        min_fresh_tiny = min_fresh_tiny.min(dur);
    }
    (fresh_tiny, min_fresh_tiny)
}

/// Verify reusing `Storage` across 3 `large -> tiny` cycles preserves exact facts, bounded retention,
/// and non-growing cycle latency.
fn check_bounded_storage_reuse<P, O>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    spec: ProviderContractSpec<'_>,
    large_src: &str,
    probe_static_name: StaticNameProbe,
    observer: &O,
) where
    P: SyntaxTreeProviderServicePort,
    O: TelemetryObserver<P::Storage>,
{
    let (fresh_tiny, min_fresh_tiny) = measure_fresh_tiny(provider, spec, probe_static_name);

    let tiny_len = u32::try_from(spec.tiny.len()).unwrap_or(u32::MAX);
    let mut min_reused_tiny = Duration::MAX;
    let mut min_large = Duration::MAX;
    let mut tiny_durs = [Duration::ZERO; STORAGE_REUSE_CYCLES];
    let mut retained_after_tiny = [0_usize; STORAGE_REUSE_CYCLES];

    let (first_large, first_large_dur) =
        run_full_walk_timed(provider, storage, spec.file, large_src, probe_static_name);
    let (first_tiny, first_tiny_dur) =
        run_full_walk_timed(provider, storage, spec.file, spec.tiny, probe_static_name);
    min_large = min_large.min(first_large_dur);
    min_reused_tiny = min_reused_tiny.min(first_tiny_dur);
    tiny_durs[0_usize] = first_tiny_dur;
    retained_after_tiny[0_usize] = observer.sample_tiny_retained(identity, 0_usize, storage);
    assert!(
        first_tiny.nodes < first_large.nodes,
        "{identity} tiny reuse >= large nodes"
    );
    assert!(
        u32::from(first_tiny.root_span.end) <= tiny_len,
        "{identity} leaked stale root span"
    );
    assert_walk_matches(
        identity,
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
        let (large_obs, large_dur) =
            run_full_walk_timed(provider, storage, spec.file, large_src, probe_static_name);
        assert_walk_matches(
            identity,
            "repeated large Storage",
            "first large Storage",
            &large_obs,
            &first_large,
        );
        let (tiny_obs, tiny_dur) =
            run_full_walk_timed(provider, storage, spec.file, spec.tiny, probe_static_name);
        min_large = min_large.min(large_dur);
        min_reused_tiny = min_reused_tiny.min(tiny_dur);
        *dur_slot = tiny_dur;
        *ret_slot = observer.sample_tiny_retained(identity, cycle, storage);
        assert!(
            tiny_obs.nodes < large_obs.nodes,
            "{identity} tiny reuse >= large nodes"
        );
        assert!(
            u32::from(tiny_obs.root_span.end) <= tiny_len,
            "{identity} leaked stale root span"
        );
        assert_walk_matches(
            identity,
            "reused Storage",
            "fresh Storage",
            &tiny_obs,
            &fresh_tiny,
        );
    }

    observer.assert_retained_non_monotonic(identity, retained_after_tiny);
    let reuse_budget = min_fresh_tiny
        .max(TIMING_FLOOR)
        .saturating_mul(MAX_REUSE_WALL_RATIO);
    assert!(
        min_reused_tiny <= reuse_budget,
        "{identity} post-large tiny reuse ({min_reused_tiny:?}) exceeded {reuse_budget:?} \
         (fresh={min_fresh_tiny:?}, large={min_large:?})"
    );
    let final_tiny_budget = tiny_durs[0_usize]
        .max(min_fresh_tiny)
        .max(TIMING_FLOOR)
        .saturating_mul(MAX_REUSE_WALL_RATIO);
    let final_tiny = tiny_durs[STORAGE_REUSE_CYCLES - 1_usize];
    assert!(
        final_tiny <= final_tiny_budget,
        "{identity} final cycle tiny reuse ({final_tiny:?}) grew beyond budget ({final_tiny_budget:?}, cycles={tiny_durs:?})"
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

/// Verify strict `O(N)` scaling of node, token, fact, and comment counts plus sub-quadratic wall time.
fn check_linearity<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    spec: ProviderContractSpec<'_>,
    probe_static_name: StaticNameProbe,
) where
    P: SyntaxTreeProviderServicePort,
{
    let base_reps = repeat_count_for(spec, LINEAR_BASE_MIN_BYTES);
    let small_src = build_repeated(spec, base_reps);
    let quad_src = build_repeated(spec, base_reps.saturating_mul(LINEAR_SCALE_FACTOR));
    let (small_obs, mut min_small) =
        run_full_walk_timed(provider, storage, spec.file, &small_src, probe_static_name);
    let (quad_obs, mut min_quad) =
        run_full_walk_timed(provider, storage, spec.file, &quad_src, probe_static_name);

    assert_linear_counts(identity, &small_obs, &quad_obs, probe_static_name);

    for _ in 1_usize..TIMING_SAMPLES {
        let (_, dur_s) =
            run_full_walk_timed(provider, storage, spec.file, &small_src, probe_static_name);
        let (_, dur_q) =
            run_full_walk_timed(provider, storage, spec.file, &quad_src, probe_static_name);
        min_small = min_small.min(dur_s);
        min_quad = min_quad.min(dur_q);
    }
    let budget = min_small.max(TIMING_FLOOR).saturating_mul(MAX_WALL_RATIO);
    assert!(
        min_quad <= budget,
        "{identity} 4N time {min_quad:?} exceeded budget {budget:?} (N={min_small:?})"
    );
}

/// Core contract runner parameterized over a static [`TelemetryObserver`].
fn run_provider_invariants<P, O>(provider: &P, spec: ProviderContractSpec<'_>, observer: &O)
where
    P: SyntaxTreeProviderServicePort,
    O: TelemetryObserver<P::Storage>,
{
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
        ryo_relations::description::types::PropertySupport::Unsupported => StaticNameProbe::Skip,
    };
    let large_src = build_repeated(spec, repeat_count_for(spec, LARGE_FILE_MIN_BYTES));
    let mut storage = provider.storage();
    check_lazy_open(
        provider,
        &mut storage,
        &identity,
        spec.file,
        &large_src,
        probe_static_name,
        observer,
    );
    check_bounded_storage_reuse(
        provider,
        &mut storage,
        &identity,
        spec,
        &large_src,
        probe_static_name,
        observer,
    );
    check_linearity(provider, &mut storage, &identity, spec, probe_static_name);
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
    run_provider_invariants(provider, spec, &StructuralOnly);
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
    run_provider_invariants(provider, spec, &ProbedObserver(probe));
}

#[cfg(test)]
#[path = "contract_test.rs"]
mod tests;

#[cfg(test)]
mod probe_test;
