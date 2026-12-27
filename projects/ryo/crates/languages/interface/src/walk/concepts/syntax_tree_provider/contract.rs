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

/// Mix arbitrary bytes into a running 64-bit FNV-1a digest.
fn mix_bytes(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

/// Mix a 32-bit integer into a running 64-bit FNV-1a digest in little-endian order.
fn mix_u32(hash: &mut u64, value: u32) {
    mix_bytes(hash, &value.to_le_bytes());
}

/// Mix a 16-bit integer into a running 64-bit FNV-1a digest in little-endian order.
fn mix_u16(hash: &mut u64, value: u16) {
    mix_bytes(hash, &value.to_le_bytes());
}

/// Minimum target byte size for the large storage-reuse probe (~16 KiB).
const LARGE_FILE_MIN_BYTES: usize = 16_384_usize;

/// Minimum target byte size for the baseline `N` linearity probe (~4 KiB).
const LINEAR_BASE_MIN_BYTES: usize = 4_096_usize;

/// Scaling factor between baseline (`N`) and scaled (`4N`) linearity inputs.
const LINEAR_SCALE_FACTOR: usize = 4_usize;

/// Maximum acceptable wall-clock ratio between `4N` and `N` (linear is ~4x; quadratic is ~16x).
const MAX_WALL_RATIO: u32 = 11_u32;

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
    /// Total `enter` / `enter_ancestor` frames opened during preorder traversal.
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
                start: 0_u32.into(),
                end: 0_u32.into(),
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
        let start = u32::from(facts.span.start);
        let end = u32::from(facts.span.end);
        assert!(
            start <= end && end <= self.out.source_len,
            "node span {start}..{end} exceeded file length {}",
            self.out.source_len
        );
        // Zero-width `0..0` spans represent parser-implied nodes (for example HTML5 implicit
        // `<head>`/`<body>`) that claim no source bytes; every source-claiming node must preserve
        // monotonic preorder `span.start` and proper nesting inside its nearest source-claiming ancestor.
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
                let p_start = u32::from(parent_span.start);
                let p_end = u32::from(parent_span.end);
                assert!(
                    start >= p_start && end <= p_end,
                    "preorder child span {start}..{end} is not nested inside parent span {p_start}..{p_end}"
                );
            }
        }
        mix_u16(&mut self.out.facts_hash, u16::from(facts.kind));
        mix_u32(&mut self.out.facts_hash, start);
        mix_u32(&mut self.out.facts_hash, end);
        self.out.nodes = self.out.nodes.saturating_add(1_usize);
        self.tok_buf.clear();
        self.tok_buf.shrink_to(256_usize);
        self.tree
            .tokens(node, TokenSelection::SignificantOnly, &mut self.tok_buf);
        for tok in &self.tok_buf {
            let t_start = u32::from(tok.span.start);
            let t_end = u32::from(tok.span.end);
            assert!(
                t_start <= t_end && t_end <= self.out.source_len,
                "token span {t_start}..{t_end} exceeded file length {}",
                self.out.source_len
            );
            mix_u16(&mut self.out.facts_hash, u16::from(tok.kind));
            mix_u32(&mut self.out.facts_hash, t_start);
            mix_u32(&mut self.out.facts_hash, t_end);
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
                    let expected = text.as_bytes();
                    assert!(
                        !self.fact_buf.is_empty(),
                        "with_fact_bytes(StaticName) returned empty bytes at {start}..{end}"
                    );
                    assert_eq!(
                        self.fact_buf.as_slice(),
                        expected,
                        "with_fact_bytes(StaticName) disagreed with fact(StaticName) at {start}..{end}"
                    );
                    self.out.static_name_hits = self.out.static_name_hits.saturating_add(1_usize);
                    self.out.name_bytes = self.out.name_bytes.saturating_add(self.fact_buf.len());
                    mix_bytes(&mut self.out.facts_hash, self.fact_buf.as_slice());
                }
                (FactBytesMatch::Found(()), other) => {
                    assert!(
                        matches!(other, SyntaxValue::Text(_)),
                        "with_fact_bytes(StaticName) returned Found while fact() returned {other:?} at {start}..{end}"
                    );
                }
                (FactBytesMatch::Absent, SyntaxValue::Text(text)) => {
                    assert!(
                        text.is_empty() && !text.is_empty(),
                        "with_fact_bytes(StaticName) returned Absent while fact() returned Text({text:?}) at {start}..{end}"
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
            let c_start = u32::from(comment.span.start);
            let c_end = u32::from(comment.span.end);
            assert!(
                c_start <= c_end && c_end <= self.0.source_len,
                "comment span {c_start}..{c_end} exceeded file length {}",
                self.0.source_len
            );
            mix_u32(&mut self.0.facts_hash, c_start);
            mix_u32(&mut self.0.facts_hash, c_end);
            mix_u32(&mut self.0.facts_hash, u32::from(comment.body.start));
            mix_u32(&mut self.0.facts_hash, u32::from(comment.body.end));
        }
        self.0.comments = comments.len();
        Ok(())
    }
}

/// Build a valid repeated source document of `repeat` copies of `spec.unit`.
fn build_repeated(spec: ProviderContractSpec<'_>, repeat: usize) -> String {
    let est = spec
        .prefix
        .len()
        .saturating_add(spec.suffix.len())
        .saturating_add(
            spec.unit
                .len()
                .saturating_add(spec.separator.len())
                .saturating_mul(repeat),
        );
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
    let status = {
        let mut session = P::Session::from((provider, &mut consumer, storage));
        session.open_tree(NameText::from(file), ByteSlice::from(source.as_bytes()))
    };
    let elapsed = start.elapsed();
    assert_eq!(
        status,
        Ok(SyntaxAcceptance::Accepted),
        "provider {} failed to open {file}",
        provider.provider_identity()
    );
    (consumer, elapsed)
}

/// Run one full walk of `source` on `storage` and return its consumer metrics.
fn run_full_walk<P>(
    provider: &P,
    storage: &mut P::Storage,
    file: &str,
    source: &str,
    probe_static_name: StaticNameProbe,
) -> FullWalkConsumer
where
    P: SyntaxTreeProviderServicePort,
{
    run_full_walk_timed(provider, storage, file, source, probe_static_name).0
}

/// Run one full walk of `source` on `storage` and return elapsed wall time.
fn measure_full_walk<P>(
    provider: &P,
    storage: &mut P::Storage,
    file: &str,
    source: &str,
    probe_static_name: StaticNameProbe,
) -> Duration
where
    P: SyntaxTreeProviderServicePort,
{
    run_full_walk_timed(provider, storage, file, source, probe_static_name).1
}

/// Verify lazy `open_tree` followed by an on-demand full walk on the same `Storage`.
fn check_lazy_open<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    spec: ProviderContractSpec<'_>,
    probe_static_name: StaticNameProbe,
) where
    P: SyntaxTreeProviderServicePort,
{
    let single = build_repeated(spec, 2_usize);
    let mut minimal = MinimalRootConsumer { runs: 0_usize };
    let min_status = {
        let mut session = P::Session::from((provider, &mut minimal, storage));
        session.open_tree(
            NameText::from(spec.file),
            ByteSlice::from(single.as_bytes()),
        )
    };
    assert_eq!(
        min_status,
        Ok(SyntaxAcceptance::Accepted),
        "provider {identity} failed minimal root-only open_tree"
    );
    assert_eq!(
        minimal.runs, 1_usize,
        "provider {identity} minimal walk must run exactly once"
    );

    let on_demand = run_full_walk(provider, storage, spec.file, &single, probe_static_name);
    assert!(
        on_demand.nodes >= 1_usize,
        "provider {identity} must visit at least root node on demand"
    );
    if probe_static_name == StaticNameProbe::Check {
        assert!(
            on_demand.static_name_hits > 0_usize && on_demand.name_bytes > 0_usize,
            "provider {identity} advertises StaticName but returned zero non-empty StaticName bytes"
        );
    }
}

/// Verify reusing the same `Storage` from a large (>= 16 KiB) file to a tiny single-line file
/// produces the exact same node count, spans, tokens, comments, and facts as a fresh `Storage`.
fn check_bounded_storage_reuse<P>(
    provider: &P,
    storage: &mut P::Storage,
    identity: &str,
    spec: ProviderContractSpec<'_>,
    probe_static_name: StaticNameProbe,
) where
    P: SyntaxTreeProviderServicePort,
{
    let unit_stride = spec
        .unit
        .len()
        .saturating_add(spec.separator.len())
        .max(1_usize);
    let large_reps = LARGE_FILE_MIN_BYTES.div_ceil(unit_stride).max(16_usize);
    let large_src = build_repeated(spec, large_reps);
    let large_obs = run_full_walk(provider, storage, spec.file, &large_src, probe_static_name);
    let tiny_obs = run_full_walk(provider, storage, spec.file, spec.tiny, probe_static_name);
    let mut fresh_storage = provider.storage();
    let fresh_tiny = run_full_walk(
        provider,
        &mut fresh_storage,
        spec.file,
        spec.tiny,
        probe_static_name,
    );
    assert!(
        tiny_obs.nodes < large_obs.nodes,
        "provider {identity} tiny reuse ({}) must have fewer nodes than large file ({})",
        tiny_obs.nodes,
        large_obs.nodes
    );
    let tiny_len = u32::try_from(spec.tiny.len()).unwrap_or(u32::MAX);
    assert!(
        u32::from(tiny_obs.root_span.end) <= tiny_len,
        "provider {identity} leaked stale root span after large->tiny storage reuse"
    );
    assert_eq!(
        tiny_obs.nodes, fresh_tiny.nodes,
        "provider {identity} reused Storage node count disagreed with fresh Storage on tiny input"
    );
    assert_eq!(
        tiny_obs.tokens, fresh_tiny.tokens,
        "provider {identity} reused Storage token count disagreed with fresh Storage on tiny input"
    );
    assert_eq!(
        tiny_obs.comments, fresh_tiny.comments,
        "provider {identity} reused Storage comment count disagreed with fresh Storage on tiny input"
    );
    assert_eq!(
        tiny_obs.root_span, fresh_tiny.root_span,
        "provider {identity} reused Storage root span disagreed with fresh Storage on tiny input"
    );
    assert_eq!(
        tiny_obs.static_name_hits, fresh_tiny.static_name_hits,
        "provider {identity} reused Storage StaticName hit count disagreed with fresh Storage"
    );
    assert_eq!(
        tiny_obs.name_bytes, fresh_tiny.name_bytes,
        "provider {identity} reused Storage StaticName byte count disagreed with fresh Storage"
    );
    assert_eq!(
        tiny_obs.facts_hash, fresh_tiny.facts_hash,
        "provider {identity} reused Storage fact digest disagreed with fresh Storage (stale state leaked)"
    );
    assert_eq!(
        tiny_obs.enters, fresh_tiny.enters,
        "provider {identity} reused Storage enter count disagreed with fresh Storage"
    );
    assert_eq!(
        tiny_obs.leaves, fresh_tiny.leaves,
        "provider {identity} reused Storage leave count disagreed with fresh Storage"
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
    let unit_stride = spec
        .unit
        .len()
        .saturating_add(spec.separator.len())
        .max(1_usize);
    let base_reps = LINEAR_BASE_MIN_BYTES.div_ceil(unit_stride).max(16_usize);
    let quad_reps = base_reps.saturating_mul(LINEAR_SCALE_FACTOR);
    let small_src = build_repeated(spec, base_reps);
    let quad_src = build_repeated(spec, quad_reps);

    let small_obs = run_full_walk(provider, storage, spec.file, &small_src, probe_static_name);
    let quad_obs = run_full_walk(provider, storage, spec.file, &quad_src, probe_static_name);

    assert!(
        quad_obs.nodes >= small_obs.nodes.saturating_mul(2_usize),
        "provider {identity} 4N input did not scale AST nodes: N={}, 4N={}",
        small_obs.nodes,
        quad_obs.nodes
    );
    assert!(
        quad_obs.nodes
            <= small_obs
                .nodes
                .saturating_mul(5_usize)
                .saturating_add(16_usize),
        "provider {identity} superlinear AST node growth: N={}, 4N={}",
        small_obs.nodes,
        quad_obs.nodes
    );
    assert!(
        quad_obs.tokens
            <= small_obs
                .tokens
                .saturating_mul(5_usize)
                .saturating_add(32_usize),
        "provider {identity} superlinear token growth: N={}, 4N={}",
        small_obs.tokens,
        quad_obs.tokens
    );

    let mut min_small = Duration::MAX;
    let mut min_quad = Duration::MAX;
    for _ in 0_usize..TIMING_SAMPLES {
        let dur_s = measure_full_walk(provider, storage, spec.file, &small_src, probe_static_name);
        if dur_s < min_small {
            min_small = dur_s;
        }
        let dur_q = measure_full_walk(provider, storage, spec.file, &quad_src, probe_static_name);
        if dur_q < min_quad {
            min_quad = dur_q;
        }
    }
    let budget = min_small.max(TIMING_FLOOR).saturating_mul(MAX_WALL_RATIO);
    assert!(
        min_quad <= budget,
        "provider {identity} exceeded sub-quadratic time budget on 4N input: N={min_small:?}, 4N={min_quad:?}, budget={budget:?}"
    );
}

/// Enforce the shared Layer-2 provider invariants on any [`SyntaxTreeProviderServicePort`]:
///
/// 1. **Lazy `open_tree`:** A minimal consumer reading only `root()` succeeds without touching
///    tokens, comments, facts, or CFG, and a subsequent on-demand walk cleanly materializes them.
/// 2. **Bounded `Storage` reuse:** Opening a large file (>= 16 KiB) followed immediately by a tiny
///    single-line file on the same `Storage` succeeds with bounded spans and zero stale state.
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
    let vocab = provider.grammar();
    assert!(
        !vocab.kinds.0.is_empty(),
        "provider {identity} grammar vocabulary must be non-empty"
    );
    let caps = provider.capabilities();
    let probe_static_name = match caps
        .supported_properties
        .support(SyntaxProperty::StaticName)
    {
        ryo_relations::description::types::PropertySupport::Supported => StaticNameProbe::Check,
        ryo_relations::description::types::PropertySupport::Unsupported => StaticNameProbe::Skip,
    };
    let mut storage = provider.storage();
    check_lazy_open(provider, &mut storage, &identity, spec, probe_static_name);
    check_bounded_storage_reuse(provider, &mut storage, &identity, spec, probe_static_name);
    check_linearity(provider, &mut storage, &identity, spec, probe_static_name);
}

#[cfg(test)]
#[path = "contract_test.rs"]
mod tests;
