//! Shared performance, laziness, and bounded-storage contract invariants for every
//! `SyntaxTreeProviderServicePort` implementation.

use super::constants::{
    LABEL_FIRST_LARGE, LABEL_FRESH_STORAGE, LABEL_REPEATED_LARGE, LABEL_REUSED_STORAGE,
    PHASE_INTEREST_SKIP, PHASE_MINIMAL_ROOT, PHASE_SKIP_ROOT,
};
use super::constants_test::{self as capabilities, FullWalkConsumerService};
use super::interface::{SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _};
use super::schema::{DocRepeatCount, MinByteTarget, SourceDocument, SourceSnippet};
use super::types::{SourceLength, TreeSessionContext};
use super::types_test::{
    self as visitors, ContractProviderIdentity, CycleIndex, DiagnosticLabel,
    InterestSkipConsumerService, NoopLexicalWalkService, OwnedIdentity, RetainedByteCount,
    RetainedCycleSamples, RunCount, STORAGE_REUSE_CYCLES, SkipRootConsumerService, SkipRootMetrics,
    StaticNameProbe, StructuralOnlyService, TelemetryObserverServicePort, VisitCount, WalkMetrics,
};
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{ByteSpan, Count, Flag, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_relations::description::types::PropertySupport;
use crate::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use crate::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Minimum target byte size for the large storage-reuse probe (~16 KiB).
const LARGE_FILE_MIN_BYTES: MinByteTarget = MinByteTarget(16_384_usize);
/// Minimum target byte size for the baseline `N` linearity probe (~4 KiB).
const LINEAR_BASE_MIN_BYTES: MinByteTarget = MinByteTarget(4_096_usize);
/// Scaling factor between baseline (`N`) and scaled (`4N`) linearity inputs.
const LINEAR_SCALE_FACTOR: usize = 4_usize;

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

/// Snapshot of observable lazy-pass counters and retained storage capacity for one provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageTelemetry {
    /// Retained heap bytes (or capacity units) currently held inside `P::Storage`.
    pub retained_bytes: usize,
    /// Cumulative count of lazy secondary pass executions (tokens, comments, facts, scopes).
    pub lazy_pass_calls: usize,
}

/// Safe read-only observer verifying structural laziness and bounded `Storage` retention.
pub trait ProviderTelemetryProbe<Storage> {
    /// Sample current retained storage capacity and cumulative lazy-pass executions.
    fn sample(&self, storage: &Storage) -> StorageTelemetry;

    /// Upper bound on retained storage capacity after completing a tiny file post-large reuse.
    fn max_retained_after_tiny(&self) -> usize;
}

/// Active observer enforcing exact lazy-pass dormancy and retained-capacity bounds via `T`.
struct ProbedObserverService<'a, T>(&'a T);

impl<Storage, T: ProviderTelemetryProbe<Storage>> TelemetryObserverServicePort<Storage>
    for ProbedObserverService<'_, T>
{
    type Mark = StorageTelemetry;

    fn mark(&self, storage: &Storage) -> StorageTelemetry {
        self.0.sample(storage)
    }

    fn assert_dormant(
        &self,
        identity: ContractProviderIdentity<'_>,
        phase: DiagnosticLabel,
        before: StorageTelemetry,
        storage: &Storage,
    ) {
        let after = self.0.sample(storage);
        assert_eq!(
            after.lazy_pass_calls, before.lazy_pass_calls,
            "provider {} eagerly triggered lazy passes during {} \
             (before={}, after={})",
            identity.0, phase.0, before.lazy_pass_calls, after.lazy_pass_calls
        );
    }

    fn assert_materialized(
        &self,
        identity: ContractProviderIdentity<'_>,
        before: StorageTelemetry,
        storage: &Storage,
    ) {
        let after = self.0.sample(storage);
        assert!(
            after.lazy_pass_calls > before.lazy_pass_calls,
            "provider {} reported zero lazy pass executions during full on-demand walk \
             (before={}, after={})",
            identity.0,
            before.lazy_pass_calls,
            after.lazy_pass_calls
        );
    }

    fn sample_tiny_retained(
        &self,
        identity: ContractProviderIdentity<'_>,
        cycle: CycleIndex,
        storage: &Storage,
    ) -> RetainedByteCount {
        let retained = self.0.sample(storage).retained_bytes;
        let limit = self.0.max_retained_after_tiny();
        assert!(
            retained <= limit,
            "provider {} retained {retained} bytes after large->tiny cycle {}, \
             exceeding cap {limit}",
            identity.0,
            cycle.0
        );
        RetainedByteCount(retained)
    }

    fn assert_retained_non_monotonic(
        &self,
        identity: ContractProviderIdentity<'_>,
        retained: RetainedCycleSamples,
    ) {
        let [r0, r1, r2] = retained.0;
        let monotonic_growth = r0 < r1 && r1 < r2;
        assert!(
            !monotonic_growth && r2 <= r0.max(r1),
            "provider {} retained storage grew across large->tiny cycles: {:?}",
            identity.0,
            retained.0
        );
    }
}

/// Minimal consumer touching only `root()` and `node(root)` without querying tokens,
/// comments, facts, or control-flow regions.
struct MinimalRootConsumerService {
    /// Number of walk invocations executed.
    runs: RunCount,
}

/// Bound walk session for [`MinimalRootConsumerService`].
struct MinimalRootWalkService<'a, T>(&'a mut MinimalRootConsumerService, &'a T);

impl<'a, T> From<(&'a mut MinimalRootConsumerService, &'a T)> for MinimalRootWalkService<'a, T> {
    fn from((consumer, tree): (&'a mut MinimalRootConsumerService, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for MinimalRootConsumerService {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = MinimalRootWalkService<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalkService
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for MinimalRootWalkService<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let facts = self.1.node(root);
        assert!(facts.span.end >= facts.span.start, "root span inverted");
        self.0.runs.0 = self.0.runs.0.saturating_add(1_usize);
        Ok(())
    }
}

/// Compute unit repeat count covering at least `min_bytes` (minimum 16 copies).
fn repeat_count_for(spec: ProviderContractSpec<'_>, min_bytes: MinByteTarget) -> DocRepeatCount {
    let stride = spec
        .unit
        .len()
        .saturating_add(spec.separator.len())
        .max(1_usize);
    DocRepeatCount(min_bytes.0.div_ceil(stride).max(16_usize))
}

/// Build a valid repeated source document of `repeat` copies of `spec.unit`.
fn build_repeated(spec: ProviderContractSpec<'_>, repeat: DocRepeatCount) -> SourceDocument {
    let stride = spec.unit.len().saturating_add(spec.separator.len());
    let est = spec
        .prefix
        .len()
        .saturating_add(spec.suffix.len())
        .saturating_add(stride.saturating_mul(repeat.0));
    let mut out = String::with_capacity(est);
    out.push_str(spec.prefix);
    for idx in 0_usize..repeat.0 {
        if idx > 0_usize {
            out.push_str(spec.separator);
        }
        out.push_str(spec.unit);
    }
    out.push_str(spec.suffix);
    SourceDocument(out)
}

/// Stateful harness executing the Layer-2 provider invariants on a shared `P::Storage`.
struct ContractRunner<'a, P: SyntaxTreeProviderServicePort, O> {
    /// Provider under verification.
    provider: &'a P,
    /// Reusable provider storage exercised across lazy, reuse, and linearity checks.
    storage: P::Storage,
    /// Non-empty provider identity string.
    identity: OwnedIdentity,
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
    O: TelemetryObserverServicePort<P::Storage>,
{
    /// Validate static provider metadata and allocate its reusable storage.
    fn new(provider: &'a P, spec: ProviderContractSpec<'a>, observer: &'a O) -> Self {
        let identity = OwnedIdentity(String::from(provider.provider_identity().as_ref()));
        assert!(
            !identity.0.is_empty(),
            "provider_identity must be non-empty"
        );
        assert!(
            !provider.grammar().kinds.0.is_empty(),
            "provider {} grammar vocabulary must be non-empty",
            identity.0
        );
        let probe_static_name =
            match provider.capabilities().supported_properties[SyntaxProperty::StaticName] {
                PropertySupport::Supported => StaticNameProbe::Check,
                PropertySupport::Unsupported => StaticNameProbe::Skip,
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

    /// Borrow the provider identity for diagnostics.
    fn identity(&self) -> ContractProviderIdentity<'_> {
        ContractProviderIdentity(self.identity.0.as_str())
    }

    /// Run one full walk of `source` on `self.storage` and return its metrics.
    fn run_full_walk(&mut self, source: SourceSnippet<'_>) -> WalkMetrics {
        let source_len = visitors::checked_source_len(Count(source.0.len()));
        let mut consumer = FullWalkConsumerService::new(source_len, self.probe_static_name);
        let status = P::Session::from((
            self.provider,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut self.storage,
            },
        ))
        .open_tree(
            NameText::from(self.spec.file),
            ByteSlice::from(source.0.as_bytes()),
        );
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "provider {} failed to open {}",
            self.identity.0,
            self.spec.file
        );
        consumer.metrics
    }

    /// Run `SkipRootConsumerService` and return its observed metrics.
    fn measure_skip_root(&mut self, large_src: SourceSnippet<'_>) -> SkipRootMetrics {
        let mut obs = SkipRootConsumerService {
            metrics: SkipRootMetrics {
                enters: VisitCount(0_usize),
                leaves: VisitCount(0_usize),
                leaf_visits: VisitCount(0_usize),
                entered_root_matches: Flag::Lowered,
            },
        };
        let status = P::Session::from((
            self.provider,
            TreeSessionContext {
                consumer: &mut obs,
                storage: &mut self.storage,
            },
        ))
        .open_tree(
            NameText::from(self.spec.file),
            ByteSlice::from(large_src.0.as_bytes()),
        );
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "{} skip-root open failed",
            self.identity.0
        );
        obs.metrics
    }

    /// Run `InterestSkipConsumerService` and assert zero visits occurred.
    fn measure_interest_skip(&mut self, large_src: SourceSnippet<'_>) {
        let mut obs = InterestSkipConsumerService {
            enters: VisitCount(0_usize),
            leaves: VisitCount(0_usize),
            leaf_visits: VisitCount(0_usize),
        };
        let status = P::Session::from((
            self.provider,
            TreeSessionContext {
                consumer: &mut obs,
                storage: &mut self.storage,
            },
        ))
        .open_tree(
            NameText::from(self.spec.file),
            ByteSlice::from(large_src.0.as_bytes()),
        );
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "{} interest-skip open failed",
            self.identity.0
        );
        assert_eq!(
            (obs.enters.0, obs.leaves.0, obs.leaf_visits.0),
            (0_usize, 0_usize, 0_usize),
            "provider {} ignored NodeInterest::SkipSubtree at root \
             (enters={}, leaves={}, leaves_visited={})",
            self.identity.0,
            obs.enters.0,
            obs.leaves.0,
            obs.leaf_visits.0
        );
    }

    /// Verify lazy `open_tree`, `WalkDecision::SkipSubtree` & `NodeInterest::SkipSubtree` pruning,
    /// and on-demand full walk on `Storage`.
    fn check_lazy_open(&mut self, large_src: SourceSnippet<'_>) {
        let before_minimal = self.observer.mark(&self.storage);
        let mut minimal = MinimalRootConsumerService {
            runs: RunCount(0_usize),
        };
        let status = P::Session::from((
            self.provider,
            TreeSessionContext {
                consumer: &mut minimal,
                storage: &mut self.storage,
            },
        ))
        .open_tree(
            NameText::from(self.spec.file),
            ByteSlice::from(large_src.0.as_bytes()),
        );
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "{} minimal open failed",
            self.identity.0
        );
        assert_eq!(
            minimal.runs.0, 1_usize,
            "{} minimal walk must run once",
            self.identity.0
        );
        self.observer.assert_dormant(
            self.identity(),
            DiagnosticLabel(PHASE_MINIMAL_ROOT),
            before_minimal,
            &self.storage,
        );

        let before_skip = self.observer.mark(&self.storage);
        let skip_root = self.measure_skip_root(large_src);
        self.observer.assert_dormant(
            self.identity(),
            DiagnosticLabel(PHASE_SKIP_ROOT),
            before_skip,
            &self.storage,
        );

        let before_interest = self.observer.mark(&self.storage);
        self.measure_interest_skip(large_src);
        self.observer.assert_dormant(
            self.identity(),
            DiagnosticLabel(PHASE_INTEREST_SKIP),
            before_interest,
            &self.storage,
        );

        let before_full = self.observer.mark(&self.storage);
        let on_demand = self.run_full_walk(large_src);
        self.observer
            .assert_materialized(self.identity(), before_full, &self.storage);

        assert!(
            on_demand.nodes.0 >= 1_usize,
            "{} must visit root on demand",
            self.identity.0
        );
        visitors::assert_lazy_open_results(
            self.identity(),
            self.probe_static_name,
            &on_demand,
            &skip_root,
        );
    }

    /// Measure fresh-storage tiny-file baseline metrics.
    fn measure_fresh_tiny(&self) -> WalkMetrics {
        let mut fresh_storage = self.provider.storage();
        let tiny_len = visitors::checked_source_len(Count(self.spec.tiny.len()));
        let mut consumer = FullWalkConsumerService::new(tiny_len, self.probe_static_name);
        let status = P::Session::from((
            self.provider,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut fresh_storage,
            },
        ))
        .open_tree(
            NameText::from(self.spec.file),
            ByteSlice::from(self.spec.tiny.as_bytes()),
        );
        assert_eq!(
            status,
            Ok(SyntaxAcceptance::Accepted),
            "provider {} failed to open {}",
            self.identity.0,
            self.spec.file
        );
        consumer.metrics
    }

    /// Validate a single tiny-file walk observation against the large walk and fresh baseline.
    fn assert_tiny_observation(
        &self,
        tiny_len: SourceLength,
        large_metrics: &WalkMetrics,
        tiny_metrics: &WalkMetrics,
        fresh_metrics: &WalkMetrics,
    ) {
        assert!(
            tiny_metrics.nodes < large_metrics.nodes,
            "{} tiny reuse >= large nodes",
            self.identity.0
        );
        assert!(
            u32::from(tiny_metrics.root_span.end) <= tiny_len.0,
            "{} leaked stale root span",
            self.identity.0
        );
        assert_walk_matches(
            self.identity(),
            DiagnosticLabel(LABEL_REUSED_STORAGE),
            DiagnosticLabel(LABEL_FRESH_STORAGE),
            tiny_metrics,
            fresh_metrics,
        );
    }

    /// Verify reusing `Storage` across 3 `large -> tiny` cycles preserves exact facts and bounded
    /// retention.
    fn check_bounded_storage_reuse(&mut self, large_src: SourceSnippet<'_>) {
        let fresh = self.measure_fresh_tiny();
        let tiny_src = SourceSnippet(self.spec.tiny);
        let tiny_len = visitors::checked_source_len(Count(self.spec.tiny.len()));
        let mut retained_after_tiny = [RetainedByteCount(0_usize); STORAGE_REUSE_CYCLES];

        let first_large = self.run_full_walk(large_src);
        let first_tiny = self.run_full_walk(tiny_src);
        retained_after_tiny[0_usize] =
            self.observer
                .sample_tiny_retained(self.identity(), CycleIndex(0_usize), &self.storage);
        self.assert_tiny_observation(tiny_len, &first_large, &first_tiny, &fresh);

        for (cycle, ret_slot) in retained_after_tiny.iter_mut().enumerate().skip(1_usize) {
            let large_obs = self.run_full_walk(large_src);
            assert_walk_matches(
                self.identity(),
                DiagnosticLabel(LABEL_REPEATED_LARGE),
                DiagnosticLabel(LABEL_FIRST_LARGE),
                &large_obs,
                &first_large,
            );
            let tiny_obs = self.run_full_walk(tiny_src);
            *ret_slot = self.observer.sample_tiny_retained(
                self.identity(),
                CycleIndex(cycle),
                &self.storage,
            );
            self.assert_tiny_observation(tiny_len, &large_obs, &tiny_obs, &fresh);
        }

        self.observer.assert_retained_non_monotonic(
            self.identity(),
            RetainedCycleSamples(retained_after_tiny),
        );
    }

    /// Verify strict `O(N)` scaling of node, token, fact, and comment counts.
    fn check_linearity(&mut self) {
        let base_reps = repeat_count_for(self.spec, LINEAR_BASE_MIN_BYTES);
        let small_src = build_repeated(self.spec, base_reps);
        let quad_src = build_repeated(
            self.spec,
            DocRepeatCount(base_reps.0.saturating_mul(LINEAR_SCALE_FACTOR)),
        );
        let small_sample = self.run_full_walk(SourceSnippet(small_src.0.as_str()));
        let quad_sample = self.run_full_walk(SourceSnippet(quad_src.0.as_str()));

        visitors::assert_linear_counts(
            self.identity(),
            &small_sample,
            &quad_sample,
            self.probe_static_name,
        );
    }
}

/// Assert two full-walk observations of the same input agree on every metric and digest.
fn assert_walk_matches(
    identity: ContractProviderIdentity<'_>,
    label: DiagnosticLabel,
    expected_label: DiagnosticLabel,
    observed: &WalkMetrics,
    expected: &WalkMetrics,
) {
    assert_eq!(
        observed.nodes, expected.nodes,
        "provider {} {} node count disagreed with {}",
        identity.0, label.0, expected_label.0
    );
    assert_eq!(
        observed, expected,
        "{} {} walk metrics/digest disagreed with {}",
        identity.0, label.0, expected_label.0
    );
}

/// Run all Layer-2 provider invariants under the selected `observer`.
fn run_invariants<P, O>(provider: &P, spec: ProviderContractSpec<'_>, observer: &O)
where
    P: SyntaxTreeProviderServicePort,
    O: TelemetryObserverServicePort<P::Storage>,
{
    let large_src = build_repeated(spec, repeat_count_for(spec, LARGE_FILE_MIN_BYTES));
    let sample = build_repeated(spec, DocRepeatCount(2_usize));
    let mut runner = ContractRunner::new(provider, spec, observer);
    runner.check_lazy_open(SourceSnippet(large_src.0.as_str()));
    runner.check_bounded_storage_reuse(SourceSnippet(large_src.0.as_str()));
    runner.check_linearity();
    capabilities::check_capability_consistency(
        runner.provider,
        ContractProviderIdentity(runner.identity.0.as_str()),
        NameText::from(runner.spec.file),
        ByteSlice::from(sample.0.as_bytes()),
        &mut runner.storage,
    );
}

/// Enforce the shared Layer-2 provider invariants on any [`SyntaxTreeProviderServicePort`].
///
/// # Panics
/// Panics if the provider violates any of the laziness, bounded storage reuse, span validity,
/// or linearity invariants.
pub fn check_provider_invariants<P>(provider: &P, spec: ProviderContractSpec<'_>)
where
    P: SyntaxTreeProviderServicePort,
{
    run_invariants(provider, spec, &StructuralOnlyService);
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
    let observer = ProbedObserverService(probe);
    run_invariants(provider, spec, &observer);
}

/// Run `open_tree` and a full preorder walk on a dedicated 2 MiB stack thread to verify
/// iterative `O(1)`-stack parsing and traversal on deeply nested (128 KiB+) inputs.
///
/// # Panics
/// Panics if spawning the 2 MiB worker thread fails, if `open_tree` returns an unexpected
/// error or undetermined status, or if traversal violates span or enter/leave balance invariants.
pub fn check_deep_nesting_probe<P>(provider: &P, file_name: NameText<'_>, source: ByteSlice<'_>)
where
    P: SyntaxTreeProviderServicePort + Sync,
{
    capabilities::run_deep_nesting_probe(provider, file_name, source);
}

#[cfg(test)]
#[test]
fn repeat_document_builder_covers_minimum_byte_target() {
    let spec = ProviderContractSpec {
        file: "sample.txt",
        tiny: "a",
        prefix: "[",
        unit: "ab",
        separator: ",",
        suffix: "]",
    };
    let count = repeat_count_for(spec, MinByteTarget(32_usize));
    let doc = build_repeated(spec, count);
    assert!(doc.0.len() >= 32_usize);
    assert_eq!(SourceSnippet(doc.0.as_str()).0, doc.0.as_str());
}
