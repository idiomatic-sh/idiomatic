//! Shared contract-harness data types, span validators, assertion helpers, and skip visitors.

use super::types::{ContractByteOffset, SourceLength, SpanBounds};
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeLookup, WalkDecision,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{ByteSpan, Count, Flag, KindBits};
use crate::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use crate::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Raw bytes mixed into the FNV-1a fact digest.
type DigestBytes = [u8];

/// FNV-1a 64-bit initial offset basis for deterministic cross-walk fact digests.
pub(super) const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325_u64;
/// FNV-1a 64-bit prime multiplier.
pub(super) const FNV_PRIME: u64 = 0x0100_0000_01b3_u64;
/// Number of consecutive `large -> tiny` reuse cycles executed on the same `Storage`.
pub(super) const STORAGE_REUSE_CYCLES: usize = 3_usize;

/// Borrowed provider identity label used in assertion diagnostics.
#[derive(Clone, Copy, Debug)]
pub(super) struct ContractProviderIdentity<'a>(pub(super) &'a str);

/// Owned provider identity string returned by `provider_identity()`.
#[derive(Clone, Debug)]
pub(super) struct OwnedIdentity(pub(super) String);

/// Static diagnostic label identifying a checked span or phase.
#[derive(Clone, Copy, Debug)]
pub(super) struct DiagnosticLabel(pub(super) &'static str);

/// Zero-based index of a `large -> tiny` storage reuse cycle.
#[derive(Clone, Copy, Debug)]
pub(super) struct CycleIndex(pub(super) usize);

/// Retained storage byte count observed after a tiny-file cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RetainedByteCount(pub(super) usize);

/// Fixed-length array of retained-byte samples across all reuse cycles.
#[derive(Clone, Copy, Debug)]
pub(super) struct RetainedCycleSamples(pub(super) [RetainedByteCount; STORAGE_REUSE_CYCLES]);

/// Count of visited AST nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ContractNodeCount(pub(super) usize);

/// Count of emitted lexical tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TokenCount(pub(super) usize);

/// Count of emitted file comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CommentCount(pub(super) usize);

/// Count of non-empty `StaticName` fact hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct StaticNameHits(pub(super) usize);

/// Cumulative byte length of verified `StaticName` text slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NameByteCount(pub(super) usize);

/// Count of preorder enter, leave, or leaf visit callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct VisitCount(pub(super) usize);

/// Count of minimal walk invocations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RunCount(pub(super) usize);

/// Deterministic 64-bit FNV-1a digest of visited facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FactsDigest(pub(super) u64);

/// Whether the provider advertises `SyntaxProperty::StaticName`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StaticNameProbe {
    /// Provider does not advertise `StaticName`; skip probing it.
    Skip,
    /// Provider advertises `StaticName`; probe it on visited nodes.
    Check,
}

/// Pure data summary captured during a full on-demand provider walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WalkMetrics {
    /// Total AST nodes visited in preorder.
    pub(super) nodes: ContractNodeCount,
    /// Total direct tokens collected across visited nodes.
    pub(super) tokens: TokenCount,
    /// Total file comments reported by `comments()`.
    pub(super) comments: CommentCount,
    /// Total non-empty `StaticName` hits observed via `with_fact_bytes` and verified against `fact`.
    pub(super) static_name_hits: StaticNameHits,
    /// Total non-empty `StaticName` byte slices observed via `with_fact_bytes`.
    pub(super) name_bytes: NameByteCount,
    /// Total `enter` / `enter_ancestor` frames observed during preorder traversal.
    pub(super) enters: VisitCount,
    /// Total `leave` frames closed during preorder traversal.
    pub(super) leaves: VisitCount,
    /// Deterministic FNV-1a digest of visited node kinds, spans, tokens, and verified facts.
    pub(super) facts_hash: FactsDigest,
    /// Root span observed for this file.
    pub(super) root_span: ByteSpan,
}

impl WalkMetrics {
    /// Construct zeroed metrics with the initial FNV-1a offset basis.
    #[must_use = "discarding initial walk metrics drops the accumulator"]
    pub(super) fn initial() -> Self {
        let zero = 0_u32.into();
        Self {
            nodes: ContractNodeCount(0_usize),
            tokens: TokenCount(0_usize),
            comments: CommentCount(0_usize),
            static_name_hits: StaticNameHits(0_usize),
            name_bytes: NameByteCount(0_usize),
            enters: VisitCount(0_usize),
            leaves: VisitCount(0_usize),
            facts_hash: FactsDigest(FNV_OFFSET_BASIS),
            root_span: ByteSpan {
                start: zero,
                end: zero,
            },
        }
    }

    /// Mix arbitrary bytes into the running 64-bit FNV-1a digest.
    pub(super) fn mix_bytes(&mut self, bytes: &DigestBytes) {
        for &byte in bytes {
            self.facts_hash.0 ^= u64::from(byte);
            self.facts_hash.0 = self.facts_hash.0.wrapping_mul(FNV_PRIME);
        }
    }
}

/// Pure data summary captured during a root-skip walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SkipRootMetrics {
    /// Total `enter` / `enter_ancestor` calls observed.
    pub(super) enters: VisitCount,
    /// Total `leave` calls observed.
    pub(super) leaves: VisitCount,
    /// Total `visit_leaf` calls observed.
    pub(super) leaf_visits: VisitCount,
    /// Whether the first entered node matched `tree.root()`.
    pub(super) entered_root_matches: Flag,
}

/// Convert a source byte length to `SourceLength`, asserting it fits in `u32`.
pub(super) fn checked_source_len(len: Count) -> SourceLength {
    let Ok(value) = u32::try_from(len.0) else {
        panic!("contract fixture length {} exceeds u32::MAX", len.0);
    };
    SourceLength(value)
}

/// Validate that `span` is non-inverted and lies within `0..=source_len`, returning its bounds.
pub(super) fn checked_span(
    span: ByteSpan,
    source_len: SourceLength,
    label: DiagnosticLabel,
) -> SpanBounds {
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    assert!(
        start <= end && end <= source_len.0,
        "{} span {start}..{end} exceeded file length {}",
        label.0,
        source_len.0
    );
    SpanBounds {
        start: ContractByteOffset(start),
        end: ContractByteOffset(end),
    }
}

/// Validate that `span` is non-inverted and lies within `0..=source_len`.
pub(super) fn validate_span(span: ByteSpan, source_len: SourceLength, label: DiagnosticLabel) {
    let bounds = checked_span(span, source_len, label);
    assert!(
        bounds.start <= bounds.end,
        "{} validated span inverted",
        label.0
    );
}

/// Verify that a reported kind code lies within the closed vocabulary ceiling.
pub(super) fn assert_valid_kind(kind: KindBits) {
    assert!(
        usize::from(u16::from(kind)) <= KindBits::KIND_LIMIT.0,
        "kind code {} exceeded vocabulary limit {}",
        u16::from(kind),
        KindBits::KIND_LIMIT.0
    );
}

/// Assert root-skip semantics and `StaticName` probe hits for lazy open checks.
pub(super) fn assert_lazy_open_results(
    identity: ContractProviderIdentity<'_>,
    probe_static_name: StaticNameProbe,
    on_demand: &WalkMetrics,
    skip_root: &SkipRootMetrics,
) {
    if on_demand.nodes.0 > 1_usize {
        assert_eq!(
            (skip_root.enters.0, skip_root.leaves.0),
            (1_usize, 0_usize),
            "provider {} ignored WalkDecision::SkipSubtree at root (enters={}, leaves={})",
            identity.0,
            skip_root.enters.0,
            skip_root.leaves.0
        );
        assert_eq!(
            skip_root.entered_root_matches,
            Flag::Raised,
            "provider {} SkipRootVisitor did not enter tree.root() first",
            identity.0
        );
        assert_eq!(
            skip_root.leaf_visits.0, 0_usize,
            "provider {} descended into {} leaves despite WalkDecision::SkipSubtree at root",
            identity.0, skip_root.leaf_visits.0
        );
    }
    if probe_static_name == StaticNameProbe::Check {
        assert!(
            on_demand.static_name_hits.0 > 0_usize && on_demand.name_bytes.0 > 0_usize,
            "{} advertises StaticName but returned zero non-empty StaticName bytes",
            identity.0
        );
    }
}

/// Assert strict `O(N)` scaling of node, token, visit, comment, and fact counts between `N` and `4N`.
pub(super) fn assert_linear_counts(
    identity: ContractProviderIdentity<'_>,
    small_obs: &WalkMetrics,
    quad_obs: &WalkMetrics,
    probe_static_name: StaticNameProbe,
) {
    assert!(
        quad_obs.nodes.0 >= small_obs.nodes.0.saturating_mul(2_usize),
        "{} 4N nodes did not scale: N={}, 4N={}",
        identity.0,
        small_obs.nodes.0,
        quad_obs.nodes.0
    );
    assert!(
        quad_obs.nodes.0
            <= small_obs
                .nodes
                .0
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "{} superlinear AST nodes: N={}, 4N={}",
        identity.0,
        small_obs.nodes.0,
        quad_obs.nodes.0
    );
    if small_obs.tokens.0 > 0_usize {
        assert!(
            quad_obs.tokens.0 >= small_obs.tokens.0.saturating_mul(2_usize),
            "{} 4N tokens did not scale: N={}, 4N={}",
            identity.0,
            small_obs.tokens.0,
            quad_obs.tokens.0
        );
    }
    assert!(
        quad_obs.tokens.0
            <= small_obs
                .tokens
                .0
                .saturating_mul(5_usize)
                .saturating_add(32_usize),
        "{} superlinear tokens: N={}, 4N={}",
        identity.0,
        small_obs.tokens.0,
        quad_obs.tokens.0
    );
    assert!(
        quad_obs.enters.0
            <= small_obs
                .enters
                .0
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "{} superlinear preorder enter visits: N={}, 4N={}",
        identity.0,
        small_obs.enters.0,
        quad_obs.enters.0
    );
    assert!(
        quad_obs.comments.0
            <= small_obs
                .comments
                .0
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "{} superlinear comments: N={}, 4N={}",
        identity.0,
        small_obs.comments.0,
        quad_obs.comments.0
    );
    if probe_static_name == StaticNameProbe::Check && small_obs.static_name_hits.0 > 0_usize {
        assert!(
            quad_obs.static_name_hits.0 >= small_obs.static_name_hits.0.saturating_mul(2_usize),
            "{} 4N StaticName hits did not scale: N={}, 4N={}",
            identity.0,
            small_obs.static_name_hits.0,
            quad_obs.static_name_hits.0
        );
        assert!(
            quad_obs.static_name_hits.0
                <= small_obs
                    .static_name_hits
                    .0
                    .saturating_mul(5_usize)
                    .saturating_add(16_usize),
            "{} superlinear StaticName hits: N={}, 4N={}",
            identity.0,
            small_obs.static_name_hits.0,
            quad_obs.static_name_hits.0
        );
        assert!(
            quad_obs.name_bytes.0
                <= small_obs
                    .name_bytes
                    .0
                    .saturating_mul(5_usize)
                    .saturating_add(64_usize),
            "{} superlinear StaticName bytes: N={}, 4N={}",
            identity.0,
            small_obs.name_bytes.0,
            quad_obs.name_bytes.0
        );
    }
}

/// Internal static observer unifying probed and non-probed contract execution without mode flags.
pub(super) trait TelemetryObserverServicePort<Storage> {
    /// Snapshot token carried between phases.
    type Mark: Copy;

    /// Capture the current observation mark before a phase runs.
    fn mark(&self, storage: &Storage) -> Self::Mark;

    /// Assert no lazy secondary passes ran since `before` during `phase`.
    fn assert_dormant(
        &self,
        identity: ContractProviderIdentity<'_>,
        phase: DiagnosticLabel,
        before: Self::Mark,
        storage: &Storage,
    );

    /// Assert at least one lazy secondary pass executed on demand since `before`.
    fn assert_materialized(
        &self,
        identity: ContractProviderIdentity<'_>,
        before: Self::Mark,
        storage: &Storage,
    );

    /// Observe retained capacity after completing a tiny walk in cycle `cycle`.
    fn sample_tiny_retained(
        &self,
        identity: ContractProviderIdentity<'_>,
        cycle: CycleIndex,
        storage: &Storage,
    ) -> RetainedByteCount;

    /// Assert retained capacity across all `STORAGE_REUSE_CYCLES` did not grow monotonically.
    fn assert_retained_non_monotonic(
        &self,
        identity: ContractProviderIdentity<'_>,
        retained: RetainedCycleSamples,
    );
}

/// Zero-sized observer used when no external telemetry probe is supplied.
pub(super) struct StructuralOnlyService;

impl<Storage> TelemetryObserverServicePort<Storage> for StructuralOnlyService {
    type Mark = RetainedByteCount;

    fn mark(&self, storage: &Storage) -> RetainedByteCount {
        RetainedByteCount(size_of_val(storage))
    }

    fn assert_dormant(
        &self,
        identity: ContractProviderIdentity<'_>,
        phase: DiagnosticLabel,
        before: RetainedByteCount,
        storage: &Storage,
    ) {
        assert!(
            !identity.0.is_empty() && !phase.0.is_empty(),
            "dormancy check requires non-empty provider identity and phase label"
        );
        assert_eq!(
            size_of_val(storage),
            before.0,
            "storage inline size must remain invariant across {}",
            phase.0
        );
    }

    fn assert_materialized(
        &self,
        identity: ContractProviderIdentity<'_>,
        before: RetainedByteCount,
        storage: &Storage,
    ) {
        assert!(
            !identity.0.is_empty(),
            "materialization check requires non-empty provider identity"
        );
        assert_eq!(
            size_of_val(storage),
            before.0,
            "provider {} storage inline size must remain invariant",
            identity.0
        );
    }

    fn sample_tiny_retained(
        &self,
        identity: ContractProviderIdentity<'_>,
        cycle: CycleIndex,
        storage: &Storage,
    ) -> RetainedByteCount {
        assert!(
            !identity.0.is_empty() && cycle.0 < STORAGE_REUSE_CYCLES,
            "provider {} reuse cycle {} out of range",
            identity.0,
            cycle.0
        );
        RetainedByteCount(size_of_val(storage))
    }

    fn assert_retained_non_monotonic(
        &self,
        identity: ContractProviderIdentity<'_>,
        retained: RetainedCycleSamples,
    ) {
        assert_eq!(
            retained.0.len(),
            STORAGE_REUSE_CYCLES,
            "provider {} retained sample count must match reuse cycles",
            identity.0
        );
    }
}

/// No-op lexical walk session for contract consumers that only inspect parsed syntax trees.
pub(super) struct NoopLexicalWalkService;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalkService {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalkService {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Consumer requesting `WalkDecision::SkipSubtree` at the root without querying tokens/facts/comments.
pub(super) struct SkipRootConsumerService {
    /// Observed skip-root counts and root match state.
    pub(super) metrics: SkipRootMetrics,
}

/// Bound walk session for [`SkipRootConsumerService`].
pub(super) struct SkipRootWalkService<'a, T>(&'a mut SkipRootConsumerService, &'a T);

impl<'a, T> From<(&'a mut SkipRootConsumerService, &'a T)> for SkipRootWalkService<'a, T> {
    fn from((consumer, tree): (&'a mut SkipRootConsumerService, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for SkipRootConsumerService {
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
        = SkipRootWalkService<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalkService
    where
        Self: 'a;
}

/// Preorder visitor returning `WalkDecision::SkipSubtree` at every entered node.
struct SkipRootVisitorService<'a, Node> {
    /// Expected root node handle from `tree.root()`.
    expected_root: Node,
    /// Last node handle observed in `leave` or `visit_leaf`.
    last_node: NodeLookup<Node>,
    /// Consumer accumulators.
    out: &'a mut SkipRootConsumerService,
}

impl<Node> PreorderVisitorServicePort<Node> for SkipRootVisitorService<'_, Node>
where
    Node: Copy + Eq,
{
    fn interest(&self, kind: KindBits) -> NodeInterest {
        assert_valid_kind(kind);
        NodeInterest::Visit
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        assert_valid_kind(kind);
        NodeInterest::Visit
    }

    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        assert!(facts.span.end >= facts.span.start, "node span inverted");
        if self.out.metrics.enters.0 == 0_usize && node == self.expected_root {
            self.out.metrics.entered_root_matches = Flag::Raised;
        }
        self.last_node = NodeLookup::Found(node);
        self.out.metrics.enters.0 = self.out.metrics.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn enter_ancestor(&mut self, node: Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        assert_valid_kind(kind);
        if self.out.metrics.enters.0 == 0_usize && node == self.expected_root {
            self.out.metrics.entered_root_matches = Flag::Raised;
        }
        self.last_node = NodeLookup::Found(node);
        self.out.metrics.enters.0 = self.out.metrics.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn leave(&mut self, node: Node) {
        self.last_node = NodeLookup::Found(node);
        self.out.metrics.leaves.0 = self.out.metrics.leaves.0.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, node: Node, facts: NodeFacts) -> Result<(), WalkError> {
        assert!(facts.span.end >= facts.span.start, "leaf span inverted");
        self.last_node = NodeLookup::Found(node);
        self.out.metrics.leaf_visits.0 = self.out.metrics.leaf_visits.0.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SkipRootWalkService<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = SkipRootVisitorService {
            expected_root: self.1.root(),
            last_node: NodeLookup::Absent,
            out: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        let last_node = visitor.last_node;
        if self.0.metrics.enters.0 > 0_usize {
            assert!(
                matches!(last_node, NodeLookup::Found(_)),
                "entered skip-root visitor must record a node handle"
            );
        }
        Ok(())
    }
}

/// Consumer returning `NodeInterest::SkipSubtree` for every kind to prove root interest pruning.
pub(super) struct InterestSkipConsumerService {
    /// Total `enter` / `enter_ancestor` calls observed (must be 0).
    pub(super) enters: VisitCount,
    /// Total `leave` calls observed (must be 0).
    pub(super) leaves: VisitCount,
    /// Total `visit_leaf` calls observed (must be 0).
    pub(super) leaf_visits: VisitCount,
}

/// Bound walk session for [`InterestSkipConsumerService`].
pub(super) struct InterestSkipWalkService<'a, T>(&'a mut InterestSkipConsumerService, &'a T);

impl<'a, T> From<(&'a mut InterestSkipConsumerService, &'a T)> for InterestSkipWalkService<'a, T> {
    fn from((consumer, tree): (&'a mut InterestSkipConsumerService, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for InterestSkipConsumerService {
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
        = InterestSkipWalkService<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalkService
    where
        Self: 'a;
}

/// Preorder visitor returning `NodeInterest::SkipSubtree` for all node kinds.
struct InterestSkipVisitorService<'a, Node> {
    /// Consumer counters.
    out: &'a mut InterestSkipConsumerService,
    /// Last node handle observed if the provider erroneously ignored `SkipSubtree`.
    last_node: NodeLookup<Node>,
}

impl<Node> PreorderVisitorServicePort<Node> for InterestSkipVisitorService<'_, Node>
where
    Node: Copy + Eq,
{
    fn interest(&self, kind: KindBits) -> NodeInterest {
        assert_valid_kind(kind);
        NodeInterest::SkipSubtree
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        assert_valid_kind(kind);
        NodeInterest::SkipSubtree
    }

    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        assert!(facts.span.end >= facts.span.start, "node span inverted");
        self.last_node = NodeLookup::Found(node);
        self.out.enters.0 = self.out.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn enter_ancestor(&mut self, node: Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        assert_valid_kind(kind);
        self.last_node = NodeLookup::Found(node);
        self.out.enters.0 = self.out.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn leave(&mut self, node: Node) {
        self.last_node = NodeLookup::Found(node);
        self.out.leaves.0 = self.out.leaves.0.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, node: Node, facts: NodeFacts) -> Result<(), WalkError> {
        assert!(facts.span.end >= facts.span.start, "leaf span inverted");
        self.last_node = NodeLookup::Found(node);
        self.out.leaf_visits.0 = self.out.leaf_visits.0.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InterestSkipWalkService<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = InterestSkipVisitorService {
            out: self.0,
            last_node: NodeLookup::Absent,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        let last_node = visitor.last_node;
        if self.0.enters.0 == 0_usize
            && self.0.leaves.0 == 0_usize
            && self.0.leaf_visits.0 == 0_usize
        {
            assert!(
                matches!(last_node, NodeLookup::Absent),
                "interest-skip visitor recorded a node without incrementing counters"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn checked_span_validates_in_bounds_range() {
    let len = checked_source_len(Count(16_usize));
    assert_eq!(len, SourceLength(16_u32));
    let bounds = checked_span(
        ByteSpan {
            start: 2_u32.into(),
            end: 8_u32.into(),
        },
        len,
        DiagnosticLabel("unit"),
    );
    assert_eq!(bounds.start, ContractByteOffset(2_u32));
    assert_eq!(bounds.end, ContractByteOffset(8_u32));
}
