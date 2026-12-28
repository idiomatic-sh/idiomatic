//! Preorder consumers and visitors shared by the `SyntaxTreeProviderServicePort` contract harness.

use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use crate::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderVisitorServicePort, PreorderWalkServicePort as _,
    SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, NodeFacts, NodeInterest, SyntaxToken, TokenSelection, WalkDecision,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{ByteSpan, Flag, KindBits, SyntaxProperty};

/// FNV-1a 64-bit initial offset basis for deterministic cross-walk fact digests.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325_u64;
/// FNV-1a 64-bit prime multiplier.
const FNV_PRIME: u64 = 0x0100_0000_01b3_u64;

/// Whether the provider advertises `SyntaxProperty::StaticName`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StaticNameProbe {
    /// Provider does not advertise `StaticName`; skip probing it.
    Skip,
    /// Provider advertises `StaticName`; probe it on visited nodes.
    Check,
}

/// Validate that `span` is non-inverted and lies within `0..=source_len`, returning `(start, end)`.
pub(super) fn checked_span(span: ByteSpan, source_len: u32, label: &str) -> (u32, u32) {
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    assert!(
        start <= end && end <= source_len,
        "{label} span {start}..{end} exceeded file length {source_len}"
    );
    (start, end)
}

/// No-op lexical walk session for contract consumers that only inspect parsed syntax trees.
pub(super) struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Minimal consumer touching only `root()` and `node(root)` without querying tokens,
/// comments, facts, or control-flow regions.
pub(super) struct MinimalRootConsumer {
    /// Number of walk invocations executed.
    pub(super) runs: usize,
}

/// Bound walk session for [`MinimalRootConsumer`].
pub(super) struct MinimalRootWalk<'a, T>(&'a mut MinimalRootConsumer, &'a T);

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

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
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

/// Consumer requesting `WalkDecision::SkipSubtree` at the root without querying tokens/facts/comments.
pub(super) struct SkipRootConsumer {
    /// Total `enter` / `enter_ancestor` calls observed.
    pub(super) enters: usize,
    /// Total `leave` calls observed.
    pub(super) leaves: usize,
    /// Total `visit_leaf` calls observed.
    pub(super) leaf_visits: usize,
    /// Whether the first entered node matched `tree.root()`.
    pub(super) entered_root_matches: Flag,
}

/// Bound walk session for [`SkipRootConsumer`].
pub(super) struct SkipRootWalk<'a, T>(&'a mut SkipRootConsumer, &'a T);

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

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

/// Preorder visitor returning `WalkDecision::SkipSubtree` at every entered node.
struct SkipRootVisitor<'a, Node> {
    /// Expected root node handle from `tree.root()`.
    expected_root: Node,
    /// Consumer accumulators.
    out: &'a mut SkipRootConsumer,
}

impl<Node> PreorderVisitorServicePort<Node> for SkipRootVisitor<'_, Node>
where
    Node: Copy + Eq,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        assert!(facts.span.end >= facts.span.start, "node span inverted");
        if self.out.enters == 0_usize && node == self.expected_root {
            self.out.entered_root_matches = Flag::Raised;
        }
        self.out.enters = self.out.enters.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn enter_ancestor(&mut self, node: Node, _: KindBits) -> Result<WalkDecision, WalkError> {
        if self.out.enters == 0_usize && node == self.expected_root {
            self.out.entered_root_matches = Flag::Raised;
        }
        self.out.enters = self.out.enters.saturating_add(1_usize);
        Ok(WalkDecision::SkipSubtree)
    }

    fn leave(&mut self, _: Node) {
        self.out.leaves = self.out.leaves.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, _: Node, facts: NodeFacts) -> Result<(), WalkError> {
        assert!(facts.span.end >= facts.span.start, "leaf span inverted");
        self.out.leaf_visits = self.out.leaf_visits.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SkipRootWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = SkipRootVisitor {
            expected_root: self.1.root(),
            out: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

/// Consumer returning `NodeInterest::SkipSubtree` for every kind to prove root interest pruning.
pub(super) struct InterestSkipConsumer {
    /// Total `enter` / `enter_ancestor` calls observed (must be 0).
    pub(super) enters: usize,
    /// Total `leave` calls observed (must be 0).
    pub(super) leaves: usize,
    /// Total `visit_leaf` calls observed (must be 0).
    pub(super) leaf_visits: usize,
}

/// Bound walk session for [`InterestSkipConsumer`].
pub(super) struct InterestSkipWalk<'a, T>(&'a mut InterestSkipConsumer, &'a T);

impl<'a, T> From<(&'a mut InterestSkipConsumer, &'a T)> for InterestSkipWalk<'a, T> {
    fn from((consumer, tree): (&'a mut InterestSkipConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for InterestSkipConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InterestSkipWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

/// Preorder visitor returning `NodeInterest::SkipSubtree` for all node kinds.
struct InterestSkipVisitor<'a>(&'a mut InterestSkipConsumer);

impl<Node> PreorderVisitorServicePort<Node> for InterestSkipVisitor<'_>
where
    Node: Copy + Eq,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::SkipSubtree
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::SkipSubtree
    }

    fn enter(&mut self, _: Node, _: NodeFacts) -> Result<WalkDecision, WalkError> {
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

    fn visit_leaf(&mut self, _: Node, _: NodeFacts) -> Result<(), WalkError> {
        self.0.leaf_visits = self.0.leaf_visits.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InterestSkipWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = InterestSkipVisitor(self.0);
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

/// Full on-demand consumer exercising preorder walk, `with_fact_bytes`, `fact`, `tokens`, and `comments`.
pub(super) struct FullWalkConsumer {
    /// Source byte length used to check every reported span stays in bounds.
    pub(super) source_len: u32,
    /// Whether the provider advertises `SyntaxProperty::StaticName`.
    pub(super) probe_static_name: StaticNameProbe,
    /// Total AST nodes visited in preorder.
    pub(super) nodes: usize,
    /// Total direct tokens collected across visited nodes.
    pub(super) tokens: usize,
    /// Total file comments reported by `comments()`.
    pub(super) comments: usize,
    /// Total non-empty `StaticName` hits observed via `with_fact_bytes` and verified against `fact`.
    pub(super) static_name_hits: usize,
    /// Total non-empty `StaticName` byte slices observed via `with_fact_bytes`.
    pub(super) name_bytes: usize,
    /// Total `enter` / `enter_ancestor` frames observed during preorder traversal.
    pub(super) enters: usize,
    /// Total `leave` frames closed during preorder traversal.
    pub(super) leaves: usize,
    /// Deterministic FNV-1a digest of visited node kinds, spans, tokens, and verified facts.
    pub(super) facts_hash: u64,
    /// Root span observed for this file.
    pub(super) root_span: ByteSpan,
}

impl FullWalkConsumer {
    /// Construct a fresh consumer for a file of `source_len` bytes.
    pub(super) fn new(source_len: usize, probe_static_name: StaticNameProbe) -> Self {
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

    /// Mix arbitrary bytes into the running 64-bit FNV-1a digest.
    fn mix_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.facts_hash ^= u64::from(byte);
            self.facts_hash = self.facts_hash.wrapping_mul(FNV_PRIME);
        }
    }
}

/// Bound walk session for [`FullWalkConsumer`].
pub(super) struct FullWalk<'a, T>(&'a mut FullWalkConsumer, &'a T);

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

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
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
    tok_buf: Vec<SyntaxToken>,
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
        self.out.mix_bytes(&u16::from(facts.kind).to_le_bytes());
        self.out.mix_bytes(&start.to_le_bytes());
        self.out.mix_bytes(&end.to_le_bytes());
        self.out.nodes = self.out.nodes.saturating_add(1_usize);
        self.tok_buf.clear();
        self.tok_buf.shrink_to(256_usize);
        self.tree
            .tokens(node, TokenSelection::SignificantOnly, &mut self.tok_buf);
        for tok in &self.tok_buf {
            let (t_start, t_end) = checked_span(tok.span, self.out.source_len, "token");
            assert_eq!(
                self.tree.has_token_kind(tok.kind),
                Flag::Raised,
                "has_token_kind({:?}) returned Lowered for emitted token at {t_start}..{t_end}",
                tok.kind
            );
            self.out.mix_bytes(&u16::from(tok.kind).to_le_bytes());
            self.out.mix_bytes(&t_start.to_le_bytes());
            self.out.mix_bytes(&t_end.to_le_bytes());
        }
        self.out.tokens = self.out.tokens.saturating_add(self.tok_buf.len());
        if self.out.probe_static_name == StaticNameProbe::Check {
            self.inspect_static_name(node, start, end)?;
        }
        Ok(())
    }

    /// Verify `with_fact_bytes(StaticName)` agrees byte-for-byte with `fact(StaticName)`.
    fn inspect_static_name(
        &mut self,
        node: T::Node,
        start: u32,
        end: u32,
    ) -> Result<(), WalkError> {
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
                self.out.mix_bytes(self.fact_buf.as_slice());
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
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for FullVisitor<'_, T> {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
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
        let mut prev_comment_start = 0_u32;
        for comment in comments {
            let (c_start, c_end) = checked_span(comment.span, self.0.source_len, "comment");
            let (b_start, b_end) = checked_span(comment.body, self.0.source_len, "comment.body");
            assert!(
                c_start >= prev_comment_start,
                "comments() out of byte order: {c_start} < {prev_comment_start}"
            );
            assert!(
                b_start >= c_start && b_end <= c_end,
                "comment body {b_start}..{b_end} escaped comment span {c_start}..{c_end}"
            );
            prev_comment_start = c_start;
            self.0.mix_bytes(&c_start.to_le_bytes());
            self.0.mix_bytes(&c_end.to_le_bytes());
            self.0.mix_bytes(&b_start.to_le_bytes());
            self.0.mix_bytes(&b_end.to_le_bytes());
        }
        self.0.comments = comments.len();
        Ok(())
    }
}
