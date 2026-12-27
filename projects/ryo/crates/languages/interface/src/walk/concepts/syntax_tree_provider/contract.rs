//! Shared performance, laziness, and bounded-storage contract invariants for every
//! `SyntaxTreeProviderServicePort` implementation.

use super::interface::{SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _};
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, NodeFacts, NodeInterest, TokenSelection, WalkDecision,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{ByteSpan, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use std::time::{Duration, Instant};

/// FNV-1a 64-bit initial offset basis for deterministic cross-walk fact digests.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325_u64;
/// FNV-1a 64-bit prime multiplier.
const FNV_PRIME: u64 = 0x0100_0000_01b3_u64;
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
/// Number of consecutive `large -> tiny` reuse cycles executed on the same `Storage`.
const STORAGE_REUSE_CYCLES: usize = 3_usize;
/// Noise floor for tiny baseline durations in unoptimized debug builds.
const TIMING_FLOOR: Duration = Duration::from_millis(2_u64);
/// Number of measured iterations per size when estimating minimum wall time.
const TIMING_SAMPLES: usize = 3_usize;

/// Validate that `span` is non-inverted and lies within `0..=source_len`, returning `(start, end)`.
fn checked_span(span: ByteSpan, source_len: u32, label: &str) -> (u32, u32) {
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    assert!(
        start <= end && end <= source_len,
        "{label} span {start}..{end} exceeded file length {source_len}"
    );
    (start, end)
}

/// Mix arbitrary bytes into a running 64-bit FNV-1a digest.
fn mix_bytes(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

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

/// Whether the provider advertises `SyntaxProperty::StaticName`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StaticNameProbe {
    /// Provider does not advertise `StaticName`; skip probing it.
    Skip,
    /// Provider advertises `StaticName`; probe it on visited nodes.
    Check,
}

/// Minimal consumer touching only `root()` and `node(root)` without querying tokens,
/// comments, facts, or control-flow regions.
struct MinimalRootConsumer {
    /// Number of walk invocations executed.
    runs: usize,
}

/// Bound walk session for [`MinimalRootConsumer`].
struct MinimalRootWalk<'a, T>(&'a mut MinimalRootConsumer, &'a T);

impl<'a, T> From<(&'a mut MinimalRootConsumer, &'a T)> for MinimalRootWalk<'a, T> {
    fn from((consumer, tree): (&'a mut MinimalRootConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for MinimalRootConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = MinimalRootWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for MinimalRootWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let facts = self.1.node(root);
        assert!(facts.span.end >= facts.span.start, "root span inverted");
        self.0.runs = self.0.runs.saturating_add(1_usize);
        Ok(())
    }
}

/// Consumer requesting `WalkDecision::Skip` at the root to prove on-demand subtree skipping.
struct SkipRootConsumer {
    /// Total `enter` / `enter_ancestor` calls observed.
    enters: usize,
    /// Total `leave` calls observed.
    leaves: usize,
    /// Total `visit_leaf` calls observed.
    leaf_visits: usize,
}

/// Bound walk session for [`SkipRootConsumer`].
struct SkipRootWalk<'a, T>(&'a mut SkipRootConsumer, &'a T);

impl<'a, T> From<(&'a mut SkipRootConsumer, &'a T)> for SkipRootWalk<'a, T> {
    fn from((consumer, tree): (&'a mut SkipRootConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for SkipRootConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = SkipRootWalk<'a, T>
    where
        Self: 'a;
}

/// Preorder visitor returning `WalkDecision::SkipSubtree` at every entered node.
struct SkipRootVisitor<'a>(&'a mut SkipRootConsumer);

impl<Node> PreorderVisitorServicePort<Node> for SkipRootVisitor<'_>
where
    Node: Copy + Eq,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, _: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        assert!(facts.span.end >= facts.span.start, "node span inverted");
        self.0.enters = self.0.enters.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn enter_ancestor(&mut self, _: Node, _: KindBits) -> Result<WalkDecision, WalkError> {
        self.0.enters = self.0.enters.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn leave(&mut self, _: Node) {
        self.0.leaves = self.0.leaves.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, _: Node, facts: NodeFacts) -> Result<(), WalkError> {
        assert!(facts.span.end >= facts.span.start, "leaf span inverted");
        self.0.leaf_visits = self.0.leaf_visits.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SkipRootWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = SkipRootVisitor(self.0);
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

/// Full on-demand consumer exercising preorder walk, `with_fact_bytes`, `fact`, `tokens`, and `comments`.
struct FullWalkConsumer {
    /// Source byte length used to check every reported span stays in bounds.
    source_len: u32,
    /// Whether the provider advertises `SyntaxProperty::StaticName`.
    probe_static_name: StaticNameProbe,
    /// Total AST nodes visited in preorder.
    nodes: usize,
    /// Total direct tokens collected across visited nodes.
    tokens: usize,
    /// Total file comments reported by `comments()`.
    comments: usize,
    /// Total non-empty `StaticName` hits observed via `with_fact_bytes` and verified against `fact`.
    static_name_hits: usize,
    /// Total non-empty `StaticName` byte slices observed via `with_fact_bytes`.
    name_bytes: usize,
    /// Total `enter` / `enter_ancestor` and `leave` frames observed during preorder traversal.
    enters: usize,
    /// Total `leave` frames closed during preorder traversal.
    leaves: usize,
    /// Deterministic FNV-1a digest of visited node kinds, spans, tokens, and verified facts.
    facts_hash: u64,
    /// Root span observed for this file.
    root_span: ByteSpan,
}

impl FullWalkConsumer {
    /// Construct a fresh consumer for a file of `source_len` bytes.
    fn new(source_len: usize, probe_static_name: StaticNameProbe) -> Self {
        let zero = 0_u32.into();
        Self {
            source_len: u32::try_from(source_len).unwrap_or(u32::MAX),
            probe_static_name,
            nodes: 0_usize,
            tokens: 0_usize,
            comments: 0_usize,
            static_name_hits: 0_usize,
            name_bytes: 0_usize,
            enters: 0_usize,
            leaves: 0_usize,
            facts_hash: FNV_OFFSET_BASIS,
            root_span: ByteSpan {
                start: zero,
                end: zero,
            },
        }
    }
}

/// Bound walk session for [`FullWalkConsumer`].
struct FullWalk<'a, T>(&'a mut FullWalkConsumer, &'a T);

impl<'a, T> From<(&'a mut FullWalkConsumer, &'a T)> for FullWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FullWalkConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FullWalkConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FullWalk<'a, T>
    where
        Self: 'a;
}

/// Preorder visitor recording node counts, direct tokens, nesting balance, and zero-copy `with_fact_bytes`.
struct FullVisitor<'a, T> {
    /// Borrowed live syntax tree.
    tree: &'a T,
    /// Consumer accumulators.
    out: &'a mut FullWalkConsumer,
    /// Reusable per-node direct token scratch buffer.
    tok_buf: Vec<crate::walk::concepts::syntax_tree::schema::SyntaxToken>,
    /// Reusable per-node scratch buffer for verifying `with_fact_bytes` against `fact`.
    fact_buf: Vec<u8>,
    /// Stack of open ancestor spans verifying proper nesting and enter/leave balance.
    open_spans: Vec<ByteSpan>,
    /// Highest `span.start` observed so far in preorder traversal.
    last_start: u32,
}

impl<T: SyntaxTreeServicePort> FullVisitor<'_, T> {
    /// Inspect one visited node for span validity, preorder nesting, direct tokens, and `StaticName` bytes.
    fn inspect_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let (start, end) = checked_span(facts.span, self.out.source_len, "node");
        if start != 0_u32 || end != 0_u32 {
            assert!(
                start >= self.last_start,
                "preorder traversal visited non-monotonic span.start: {start} < {}",
                self.last_start
            );
            self.last_start = start;
            if let Some(parent_span) = self
                .open_spans
                .iter()
                .rev()
                .find(|span| u32::from(span.start) != 0_u32 || u32::from(span.end) != 0_u32)
            {
                let (p_start, p_end) = (u32::from(parent_span.start), u32::from(parent_span.end));
                assert!(
                    start >= p_start && end <= p_end,
                    "preorder child span {start}..{end} is not nested inside parent span {p_start}..{p_end}"
                );
            }
        }
        mix_bytes(
            &mut self.out.facts_hash,
            &u16::from(facts.kind).to_le_bytes(),
        );
        mix_bytes(&mut self.out.facts_hash, &start.to_le_bytes());
        mix_bytes(&mut self.out.facts_hash, &end.to_le_bytes());
        self.out.nodes = self.out.nodes.saturating_add(1_usize);
        self.tok_buf.clear();
        self.tok_buf.shrink_to(256_usize);
        self.tree
            .tokens(node, TokenSelection::SignificantOnly, &mut self.tok_buf);
        for tok in &self.tok_buf {
            let (t_start, t_end) = checked_span(tok.span, self.out.source_len, "token");
            mix_bytes(&mut self.out.facts_hash, &u16::from(tok.kind).to_le_bytes());
            mix_bytes(&mut self.out.facts_hash, &t_start.to_le_bytes());
            mix_bytes(&mut self.out.facts_hash, &t_end.to_le_bytes());
        }
        self.out.tokens = self.out.tokens.saturating_add(self.tok_buf.len());
        if self.out.probe_static_name == StaticNameProbe::Check {
            self.fact_buf.clear();
            self.fact_buf.shrink_to(256_usize);
            let fact_buf = &mut self.fact_buf;
            let found = self
                .tree
                .with_fact_bytes(node, SyntaxProperty::StaticName, |bytes| {
                    fact_buf.extend_from_slice(bytes);
                })?;
            let direct = self.tree.fact(node, SyntaxProperty::StaticName)?;
            match (found, direct) {
                (FactBytesMatch::Found(()), SyntaxValue::Text(text)) => {
                    assert!(
                        !self.fact_buf.is_empty(),
                        "empty StaticName bytes at {start}..{end}"
                    );
                    assert_eq!(
                        self.fact_buf.as_slice(),
                        text.as_bytes(),
                        "with_fact_bytes(StaticName) disagreed with fact(StaticName) at {start}..{end}"
                    );
                    self.out.static_name_hits = self.out.static_name_hits.saturating_add(1_usize);
                    self.out.name_bytes = self.out.name_bytes.saturating_add(self.fact_buf.len());
                    mix_bytes(&mut self.out.facts_hash, self.fact_buf.as_slice());
                }
                (FactBytesMatch::Found(()), other) => {
                    assert!(
                        matches!(other, SyntaxValue::Text(_)),
                        "with_fact_bytes(StaticName) Found vs fact() {other:?} at {start}..{end}"
                    );
                }
                (FactBytesMatch::Absent, SyntaxValue::Text(text)) => {
                    assert!(
                        text.is_empty() && !text.is_empty(),
                        "with_fact_bytes(StaticName) Absent vs fact() Text({text:?}) at {start}..{end}"
                    );
                }
                (FactBytesMatch::Absent, _) => {}
            }
        }
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for FullVisitor<'_, T> {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.inspect_node(node, facts)?;
        self.open_spans.push(facts.span);
        self.out.enters = self.out.enters.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, node: T::Node, _: KindBits) -> Result<WalkDecision, WalkError> {
        let span = self.tree.node(node).span;
        self.open_spans.push(span);
        self.out.enters = self.out.enters.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: T::Node) {
        assert!(
            self.open_spans.pop().is_some(),
            "preorder traversal called leave() without a matching enter()"
        );
        self.out.leaves = self.out.leaves.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.inspect_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FullWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        self.0.root_span = self.1.node(root).span;
        let mut visitor = FullVisitor {
            tree: self.1,
            out: self.0,
            tok_buf: Vec::new(),
            fact_buf: Vec::new(),
            open_spans: Vec::new(),
            last_start: 0_u32,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        assert!(
            visitor.open_spans.is_empty(),
            "preorder walk finished with {} unclosed enter() frames",
            visitor.open_spans.len()
        );
        assert_eq!(
            visitor.out.enters, visitor.out.leaves,
            "preorder walk enter/leave mismatch: enters={} leaves={}",
            visitor.out.enters, visitor.out.leaves
        );
        let comments = self.1.comments();
        for comment in comments {
            let (c_start, c_end) = checked_span(comment.span, self.0.source_len, "comment");
            mix_bytes(&mut self.0.facts_hash, &c_start.to_le_bytes());
            mix_bytes(&mut self.0.facts_hash, &c_end.to_le_bytes());
            mix_bytes(
                &mut self.0.facts_hash,
                &u32::from(comment.body.start).to_le_bytes(),
            );
            mix_bytes(
                &mut self.0.facts_hash,
                &u32::from(comment.body.end).to_le_bytes(),
            );
        }
        self.0.comments = comments.len();
        Ok(())
    }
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

/// Verify lazy `open_tree`, `WalkDecision::SkipSubtree` pruning, and on-demand full walk on `Storage`.
fn check_lazy_open<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    file: &str,
    large_src: &str,
    probe_static_name: StaticNameProbe,
) where
    P: SyntaxTreeProviderServicePort,
{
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

    let mut skip_root = SkipRootConsumer {
        enters: 0_usize,
        leaves: 0_usize,
        leaf_visits: 0_usize,
    };
    let skip_status = P::Session::from((provider, &mut skip_root, storage))
        .open_tree(NameText::from(file), ByteSlice::from(large_src.as_bytes()));
    assert_eq!(
        skip_status,
        Ok(SyntaxAcceptance::Accepted),
        "{identity} skip-root open failed"
    );

    let mut min_full = Duration::MAX;
    let mut on_demand = FullWalkConsumer::new(large_src.len(), probe_static_name);
    for _ in 0_usize..TIMING_SAMPLES {
        let (obs, elapsed) =
            run_full_walk_timed(provider, storage, file, large_src, probe_static_name);
        min_full = min_full.min(elapsed);
        on_demand = obs;
    }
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
            skip_root.leaf_visits, 0_usize,
            "provider {identity} descended into {} leaves despite WalkDecision::Skip at root",
            skip_root.leaf_visits
        );
    }
    let lazy_budget = min_full.saturating_add(TIMING_FLOOR).saturating_mul(2_u32);
    assert!(
        min_minimal <= lazy_budget,
        "{identity} minimal open ({min_minimal:?}) exceeded budget ({lazy_budget:?}, full={min_full:?})"
    );
    if probe_static_name == StaticNameProbe::Check {
        assert!(
            on_demand.static_name_hits > 0_usize && on_demand.name_bytes > 0_usize,
            "{identity} advertises StaticName but returned zero non-empty StaticName bytes"
        );
    }
}

/// Assert two full-walk observations of the same tiny input agree on every metric and digest.
fn assert_tiny_matches_fresh(identity: &str, reused: &FullWalkConsumer, fresh: &FullWalkConsumer) {
    assert_eq!(
        reused.nodes, fresh.nodes,
        "provider {identity} reused Storage node count disagreed with fresh Storage on tiny input"
    );
    assert_eq!(
        (reused.tokens, reused.comments, reused.root_span),
        (fresh.tokens, fresh.comments, fresh.root_span),
        "{identity} reused Storage tokens/comments/root disagreed with fresh Storage"
    );
    assert_eq!(
        (
            reused.static_name_hits,
            reused.name_bytes,
            reused.facts_hash
        ),
        (fresh.static_name_hits, fresh.name_bytes, fresh.facts_hash),
        "{identity} reused Storage fact digest disagreed with fresh Storage"
    );
    assert_eq!(
        (reused.enters, reused.leaves),
        (fresh.enters, fresh.leaves),
        "{identity} reused Storage enter/leave counts disagreed with fresh Storage"
    );
}

/// Verify reusing `Storage` across large -> tiny cycles preserves exact facts and bounded time.
fn check_bounded_storage_reuse<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    spec: ProviderContractSpec<'_>,
    large_src: &str,
    probe_static_name: StaticNameProbe,
) where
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

    let tiny_len = u32::try_from(spec.tiny.len()).unwrap_or(u32::MAX);
    let mut min_reused_tiny = Duration::MAX;
    let mut min_large = Duration::MAX;
    for _ in 0_usize..STORAGE_REUSE_CYCLES {
        let (large_obs, large_dur) =
            run_full_walk_timed(provider, storage, spec.file, large_src, probe_static_name);
        let (tiny_obs, tiny_dur) =
            run_full_walk_timed(provider, storage, spec.file, spec.tiny, probe_static_name);
        min_large = min_large.min(large_dur);
        min_reused_tiny = min_reused_tiny.min(tiny_dur);
        assert!(
            tiny_obs.nodes < large_obs.nodes,
            "{identity} tiny reuse >= large nodes"
        );
        assert!(
            u32::from(tiny_obs.root_span.end) <= tiny_len,
            "{identity} leaked stale root span"
        );
        assert_tiny_matches_fresh(identity, &tiny_obs, &fresh_tiny);
    }
    let reuse_budget = min_fresh_tiny
        .max(TIMING_FLOOR)
        .saturating_mul(MAX_REUSE_WALL_RATIO);
    assert!(
        min_reused_tiny <= reuse_budget,
        "{identity} post-large tiny reuse ({min_reused_tiny:?}) exceeded {reuse_budget:?} (fresh={min_fresh_tiny:?}, large={min_large:?})"
    );
}

/// Verify structural and wall-clock linearity between `N` and `4N` scaled inputs.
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

/// Enforce the shared Layer-2 provider invariants on any [`SyntaxTreeProviderServicePort`]:
///
/// 1. **Lazy `open_tree` & `WalkDecision::SkipSubtree`:** Minimal root-only open and root-skip
///    preorder avoid full-tree work while on-demand full walks materialize nodes, tokens, and facts.
/// 2. **Bounded `Storage` reuse:** Repeated large (>= 16 KiB) -> tiny cycles on the same `Storage`
///    produce exact deterministic facts and keep post-large tiny walk time bounded.
/// 3. **Linearity (`N` vs `4N`):** Full `open_tree` + preorder walk + `with_fact_bytes` +
///    `tokens` + `comments` scales linearly in nodes/tokens and sub-quadratically in wall time.
///
/// # Panics
/// Panics if the provider violates any of the laziness, bounded storage reuse, span validity,
/// or linearity invariants above.
pub fn check_provider_invariants<P>(provider: &P, spec: ProviderContractSpec<'_>)
where
    P: SyntaxTreeProviderServicePort,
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
    );
    check_bounded_storage_reuse(
        provider,
        &mut storage,
        &identity,
        spec,
        &large_src,
        probe_static_name,
    );
    check_linearity(provider, &mut storage, &identity, spec, probe_static_name);
}

#[cfg(test)]
#[path = "contract_test.rs"]
mod tests;
