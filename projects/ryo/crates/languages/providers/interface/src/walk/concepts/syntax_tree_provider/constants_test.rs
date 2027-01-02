//! Full on-demand walk and exhaustive capability self-consistency checks for
//! `SyntaxTreeProviderServicePort` implementations.

use super::constants::{
    SPAN_CAPABILITY_NODE, SPAN_COMMENT, SPAN_COMMENT_BODY, SPAN_DEEP_LEAF, SPAN_DEEP_NODE,
    SPAN_NODE, SPAN_SCOPED_DIRECTIVE, SPAN_TOKEN, THREAD_DEEP_NESTING_PROBE,
};
use super::types::{ContractByteOffset, SourceLength, TreeSessionContext};
use super::types_test::{
    self as visitors, ContractNodeCount, ContractProviderIdentity, DiagnosticLabel,
    NoopLexicalWalkService, StaticNameProbe, VisitCount, WalkMetrics,
};
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FileSemanticSummary, NodeFacts, NodeInterest, NodeList, NodeLookup,
    ScopedDirectiveList, SyntaxFactBytesView, SyntaxTokenList, TokenSelection, WalkDecision,
};
use crate::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{
    BindingRootSupport, ByteSpan, Count, DirectiveSupport, Flag, KindBits, NameText,
    ProviderCapabilities, SyntaxAcceptance, SyntaxProperty,
};
use ryo_relations::description::types::PropertySupport;
use std::thread::Builder;
use crate::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use crate::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Dedicated 2 MiB thread stack budget enforcing iterative `O(1)`-stack parsing and traversal.
const DEEP_NESTING_STACK_BYTES: usize = 2_usize * 1024_usize * 1024_usize;

/// Scratch byte buffer used to verify zero-copy `with_fact_bytes` against `fact`.
type FactByteBuffer = Vec<u8>;

/// Full on-demand consumer exercising preorder walk, `with_fact_bytes`, `fact`, `tokens`, and `comments`.
pub(super) struct FullWalkConsumerService {
    /// Source byte length used to check every reported span stays in bounds.
    source_len: SourceLength,
    /// Whether the provider advertises `SyntaxProperty::StaticName`.
    probe_static_name: StaticNameProbe,
    /// Collected walk metrics and deterministic digest.
    pub(super) metrics: WalkMetrics,
}

impl FullWalkConsumerService {
    /// Construct a fresh consumer for a file of `source_len` bytes.
    #[must_use = "discarding the consumer drops the full-walk harness"]
    pub(super) fn new(source_len: SourceLength, probe_static_name: StaticNameProbe) -> Self {
        Self {
            source_len,
            probe_static_name,
            metrics: WalkMetrics::initial(),
        }
    }
}

/// Bound walk session for [`FullWalkConsumerService`].
pub(super) struct FullWalkService<'a, T>(&'a mut FullWalkConsumerService, &'a T);

impl<'a, T> From<(&'a mut FullWalkConsumerService, &'a T)> for FullWalkService<'a, T> {
    fn from((consumer, tree): (&'a mut FullWalkConsumerService, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FullWalkConsumerService {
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
        = FullWalkService<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalkService
    where
        Self: 'a;
}

/// Preorder visitor recording node counts, direct tokens, nesting balance, and zero-copy `with_fact_bytes`.
struct FullVisitorService<'a, T: SyntaxTreeServicePort> {
    /// Borrowed live syntax tree.
    tree: &'a T,
    /// Consumer accumulators.
    out: &'a mut FullWalkConsumerService,
    /// Reusable per-node direct token scratch buffer.
    tok_buf: SyntaxTokenList,
    /// Reusable per-node scratch buffer for verifying `with_fact_bytes` against `fact`.
    fact_buf: FactByteBuffer,
    /// Stack of open ancestor spans verifying proper nesting and enter/leave balance.
    open_spans: Vec<ByteSpan>,
    /// Stack of open ancestor node handles verifying LIFO enter/leave pairing.
    open_nodes: Vec<T::Node>,
    /// Highest `span.start` observed so far in preorder traversal.
    last_start: ContractByteOffset,
}

impl<T: SyntaxTreeServicePort> FullVisitorService<'_, T> {
    /// Inspect one visited node for span validity, preorder nesting, direct tokens, and `StaticName` bytes.
    fn inspect_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let bounds =
            visitors::checked_span(facts.span, self.out.source_len, DiagnosticLabel(SPAN_NODE));
        if bounds.start.0 != 0_u32 || bounds.end.0 != 0_u32 {
            assert!(
                bounds.start >= self.last_start,
                "preorder traversal visited non-monotonic span.start: {} < {}",
                bounds.start.0,
                self.last_start.0
            );
            self.last_start = bounds.start;
            if let Some(parent_span) = self
                .open_spans
                .iter()
                .rev()
                .find(|span| u32::from(span.start) != 0_u32 || u32::from(span.end) != 0_u32)
            {
                let (p_start, p_end) = (u32::from(parent_span.start), u32::from(parent_span.end));
                assert!(
                    bounds.start.0 >= p_start && bounds.end.0 <= p_end,
                    "preorder child span {}..{} is not nested inside parent span {p_start}..{p_end}",
                    bounds.start.0,
                    bounds.end.0
                );
            }
        }
        self.out
            .metrics
            .mix_bytes(&u16::from(facts.kind).to_le_bytes());
        self.out.metrics.mix_bytes(&bounds.start.0.to_le_bytes());
        self.out.metrics.mix_bytes(&bounds.end.0.to_le_bytes());
        self.out.metrics.nodes.0 = self.out.metrics.nodes.0.saturating_add(1_usize);
        self.tok_buf.0.clear();
        self.tok_buf.0.shrink_to(256_usize);
        self.tree
            .tokens(node, TokenSelection::SignificantOnly, &mut self.tok_buf);
        for tok in &self.tok_buf.0 {
            let tok_bounds =
                visitors::checked_span(tok.span, self.out.source_len, DiagnosticLabel(SPAN_TOKEN));
            assert_eq!(
                self.tree.has_token_kind(tok.kind),
                Flag::Raised,
                "has_token_kind({:?}) returned Lowered for emitted token at {}..{}",
                tok.kind,
                tok_bounds.start.0,
                tok_bounds.end.0
            );
            self.out
                .metrics
                .mix_bytes(&u16::from(tok.kind).to_le_bytes());
            self.out
                .metrics
                .mix_bytes(&tok_bounds.start.0.to_le_bytes());
            self.out.metrics.mix_bytes(&tok_bounds.end.0.to_le_bytes());
        }
        let tokens = &mut self.out.metrics.tokens.0;
        *tokens = tokens.saturating_add(self.tok_buf.0.len());
        if self.out.probe_static_name == StaticNameProbe::Check {
            self.inspect_static_name(node, bounds.start, bounds.end)?;
        }
        Ok(())
    }

    /// Verify `fact_bytes(StaticName)` agrees byte-for-byte with `fact(StaticName)`.
    fn inspect_static_name(
        &mut self,
        node: T::Node,
        start: ContractByteOffset,
        end: ContractByteOffset,
    ) -> Result<(), WalkError> {
        self.fact_buf.clear();
        self.fact_buf.shrink_to(256_usize);
        let found = self.tree.fact_bytes(node, SyntaxProperty::StaticName)?;
        let direct = self.tree.fact(node, SyntaxProperty::StaticName)?;
        match (SyntaxFactBytesView::from(&found), direct) {
            (SyntaxFactBytesView::Bytes(bytes), SyntaxValue::Text(text)) => {
                self.fact_buf.extend_from_slice(<&[u8]>::from(bytes));
                assert!(
                    !self.fact_buf.is_empty(),
                    "empty StaticName bytes at {}..{}",
                    start.0,
                    end.0
                );
                assert_eq!(
                    self.fact_buf.as_slice(),
                    text.as_bytes(),
                    "fact_bytes(StaticName) disagreed with fact(StaticName) at {}..{}",
                    start.0,
                    end.0
                );
                self.out.metrics.static_name_hits.0 =
                    self.out.metrics.static_name_hits.0.saturating_add(1_usize);
                self.out.metrics.name_bytes.0 = self
                    .out
                    .metrics
                    .name_bytes
                    .0
                    .saturating_add(self.fact_buf.len());
                self.out.metrics.mix_bytes(self.fact_buf.as_slice());
            }
            (SyntaxFactBytesView::Bytes(_), other) => {
                assert!(
                    matches!(other, SyntaxValue::Text(_)),
                    "fact_bytes(StaticName) Found vs fact() {other:?} at {}..{}",
                    start.0,
                    end.0
                );
            }
            (SyntaxFactBytesView::Absent, SyntaxValue::Text(text)) => {
                assert!(
                    text.is_empty() && !text.is_empty(),
                    "fact_bytes(StaticName) Absent vs fact() Text({text:?}) at {}..{}",
                    start.0,
                    end.0
                );
            }
            (SyntaxFactBytesView::Absent, _) => {}
        }
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for FullVisitorService<'_, T> {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        visitors::assert_valid_kind(kind);
        NodeInterest::Visit
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        visitors::assert_valid_kind(kind);
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.inspect_node(node, facts)?;
        self.open_spans.push(facts.span);
        self.open_nodes.push(node);
        self.out.metrics.enters.0 = self.out.metrics.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        visitors::assert_valid_kind(kind);
        let span = self.tree.node(node).span;
        self.open_spans.push(span);
        self.open_nodes.push(node);
        self.out.metrics.enters.0 = self.out.metrics.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: T::Node) {
        assert!(
            self.open_spans.pop().is_some(),
            "preorder traversal called leave() without a matching enter()"
        );
        assert!(
            self.open_nodes.pop() == Some(node),
            "preorder traversal leave() node did not match most recent enter()"
        );
        self.out.metrics.leaves.0 = self.out.metrics.leaves.0.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.inspect_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FullWalkService<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        self.0.metrics.root_span = self.1.node(root).span;
        let mut visitor = FullVisitorService {
            tree: self.1,
            out: self.0,
            tok_buf: SyntaxTokenList(Vec::new()),
            fact_buf: Vec::new(),
            open_spans: Vec::new(),
            open_nodes: Vec::new(),
            last_start: ContractByteOffset(0_u32),
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        assert!(
            visitor.open_spans.is_empty(),
            "preorder walk finished with {} unclosed enter() frames",
            visitor.open_spans.len()
        );
        assert_eq!(
            visitor.out.metrics.enters, visitor.out.metrics.leaves,
            "preorder walk enter/leave mismatch: enters={} leaves={}",
            visitor.out.metrics.enters.0, visitor.out.metrics.leaves.0
        );
        let comments = self.1.comments();
        let mut prev_comment_start = ContractByteOffset(0_u32);
        for comment in comments {
            let c_bounds = visitors::checked_span(
                comment.span,
                self.0.source_len,
                DiagnosticLabel(SPAN_COMMENT),
            );
            let b_bounds = visitors::checked_span(
                comment.body,
                self.0.source_len,
                DiagnosticLabel(SPAN_COMMENT_BODY),
            );
            assert!(
                c_bounds.start >= prev_comment_start,
                "comments() out of byte order: {} < {}",
                c_bounds.start.0,
                prev_comment_start.0
            );
            assert!(
                b_bounds.start >= c_bounds.start && b_bounds.end <= c_bounds.end,
                "comment body {}..{} escaped comment span {}..{}",
                b_bounds.start.0,
                b_bounds.end.0,
                c_bounds.start.0,
                c_bounds.end.0
            );
            prev_comment_start = c_bounds.start;
            self.0.metrics.mix_bytes(&c_bounds.start.0.to_le_bytes());
            self.0.metrics.mix_bytes(&c_bounds.end.0.to_le_bytes());
            self.0.metrics.mix_bytes(&b_bounds.start.0.to_le_bytes());
            self.0.metrics.mix_bytes(&b_bounds.end.0.to_le_bytes());
        }
        self.0.metrics.comments.0 = comments.len();
        Ok(())
    }
}

/// Consumer verifying exhaustive capability self-consistency on every visited AST node.
struct CapabilityCheckConsumerService<'a> {
    /// Provider identity string for diagnostic assertion messages.
    identity: ContractProviderIdentity<'a>,
    /// Declared capability contract of the provider under test.
    capabilities: ProviderCapabilities,
    /// File byte length for validating directive and node spans.
    source_len: SourceLength,
    /// Total AST nodes inspected across the file.
    visited_nodes: ContractNodeCount,
}

/// Bound tree walk session for [`CapabilityCheckConsumerService`].
struct CapabilityCheckWalkService<'a, 'id, T>(&'a mut CapabilityCheckConsumerService<'id>, &'a T);

impl<'a, 'id, T> From<(&'a mut CapabilityCheckConsumerService<'id>, &'a T)>
    for CapabilityCheckWalkService<'a, 'id, T>
{
    fn from((consumer, tree): (&'a mut CapabilityCheckConsumerService<'id>, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<'id> TreeConsumerServicePort for CapabilityCheckConsumerService<'id> {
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
        = CapabilityCheckWalkService<'a, 'id, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalkService
    where
        Self: 'a;
}

/// Preorder visitor checking every catalog `SyntaxProperty` against `ProviderCapabilities`.
struct CapabilityVisitorService<'a, 'id, T: SyntaxTreeServicePort> {
    /// Borrowed syntax tree under inspection.
    tree: &'a T,
    /// Consumer state carrying capabilities and source length.
    out: &'a mut CapabilityCheckConsumerService<'id>,
    /// Reusable byte buffer for verifying `with_fact_bytes(ExpressionKey)`.
    expr_buf: FactByteBuffer,
    /// Last node handle observed across callbacks.
    last_node: NodeLookup<T::Node>,
}

impl<T: SyntaxTreeServicePort> CapabilityVisitorService<'_, '_, T> {
    /// Verify `fact` and `with_fact_bytes(ExpressionKey)` self-consistency on one visited node.
    fn verify_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let bounds = visitors::checked_span(
            facts.span,
            self.out.source_len,
            DiagnosticLabel(SPAN_CAPABILITY_NODE),
        );
        self.out.visited_nodes.0 = self.out.visited_nodes.0.saturating_add(1_usize);
        let supported = self.out.capabilities.supported_properties;
        for prop in SyntaxProperty::ALL {
            let outcome = self.tree.fact(node, prop);
            match supported[prop] {
                PropertySupport::Supported => {
                    if let Err(err) = outcome {
                        panic!(
                            "provider {} advertised {prop:?} as Supported but fact() returned Err({err:?}) at {}..{}",
                            self.out.identity.0, bounds.start.0, bounds.end.0
                        );
                    }
                }
                PropertySupport::Unsupported => {
                    assert_eq!(
                        outcome,
                        Err(WalkError::Unsupported),
                        "provider {} marked {prop:?} as Unsupported but fact() returned {outcome:?} at {}..{}",
                        self.out.identity.0,
                        bounds.start.0,
                        bounds.end.0
                    );
                }
            }
        }
        if supported[SyntaxProperty::ExpressionKey] == PropertySupport::Supported {
            self.verify_expression_key_bytes(node, bounds.start, bounds.end)?;
        }
        Ok(())
    }

    /// Verify `fact_bytes(ExpressionKey)` agrees byte-for-byte with `fact(ExpressionKey)`.
    fn verify_expression_key_bytes(
        &mut self,
        node: T::Node,
        start: ContractByteOffset,
        end: ContractByteOffset,
    ) -> Result<(), WalkError> {
        self.expr_buf.clear();
        self.expr_buf.shrink_to(256_usize);
        let found = self.tree.fact_bytes(node, SyntaxProperty::ExpressionKey)?;
        let direct = self.tree.fact(node, SyntaxProperty::ExpressionKey)?;
        match (SyntaxFactBytesView::from(&found), direct) {
            (SyntaxFactBytesView::Bytes(bytes), SyntaxValue::Expression(expr)) => {
                self.expr_buf.extend_from_slice(<&[u8]>::from(bytes));
                assert_eq!(
                    self.expr_buf.as_slice(),
                    expr.shape.as_bytes(),
                    "provider {} fact_bytes(ExpressionKey) disagreed with fact(ExpressionKey).shape at {}..{}",
                    self.out.identity.0,
                    start.0,
                    end.0
                );
            }
            (SyntaxFactBytesView::Bytes(bytes), SyntaxValue::Text(text)) => {
                self.expr_buf.extend_from_slice(<&[u8]>::from(bytes));
                assert_eq!(
                    self.expr_buf.as_slice(),
                    text.as_bytes(),
                    "provider {} fact_bytes(ExpressionKey) disagreed with fact(ExpressionKey) text at {}..{}",
                    self.out.identity.0,
                    start.0,
                    end.0
                );
            }
            (SyntaxFactBytesView::Absent, SyntaxValue::Absent) => {}
            (found_state, other) => {
                assert!(
                    matches!(found_state, SyntaxFactBytesView::Absent)
                        && matches!(other, SyntaxValue::Absent),
                    "provider {} fact_bytes(ExpressionKey) returned {found_state:?} while fact(ExpressionKey) returned {other:?} at {}..{}",
                    self.out.identity.0,
                    start.0,
                    end.0
                );
            }
        }
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node>
    for CapabilityVisitorService<'_, '_, T>
{
    fn interest(&self, kind: KindBits) -> NodeInterest {
        visitors::assert_valid_kind(kind);
        NodeInterest::Visit
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        visitors::assert_valid_kind(kind);
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.last_node = NodeLookup::Found(node);
        self.verify_node(node, facts)?;
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        visitors::assert_valid_kind(kind);
        self.last_node = NodeLookup::Found(node);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: T::Node) {
        self.last_node = NodeLookup::Found(node);
    }

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.last_node = NodeLookup::Found(node);
        self.verify_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CapabilityCheckWalkService<'_, '_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = CapabilityVisitorService {
            tree: self.1,
            out: self.0,
            expr_buf: Vec::new(),
            last_node: NodeLookup::Absent,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        let last_node = visitor.last_node;
        if self.0.visited_nodes.0 > 0_usize {
            assert!(
                matches!(last_node, NodeLookup::Found(_)),
                "capability visitor visited nodes without recording handle"
            );
        }

        if self.0.capabilities.binding_root_axis == BindingRootSupport::Supported {
            let mut bindings = NodeList(Vec::new());
            self.1
                .binding_nodes(BindingNodeFilter::AllBindings, &mut bindings);
            let summary = self.1.semantic_summary();
            assert!(
                matches!(summary, FileSemanticSummary::Supported(_)),
                "provider {} advertises binding_root_axis=Supported but semantic_summary() returned {summary:?}",
                self.0.identity.0
            );
        }

        if self.0.capabilities.scoped_directives == DirectiveSupport::ScopedAttributes {
            let mut directives = ScopedDirectiveList(Vec::new());
            self.1.scoped_directives(&mut directives);
            for directive in &directives.0 {
                visitors::validate_span(
                    directive.scope,
                    self.0.source_len,
                    DiagnosticLabel(SPAN_SCOPED_DIRECTIVE),
                );
            }
        }

        Ok(())
    }
}

/// Run exhaustive capability self-consistency checks across a pre-built representative sample.
pub(super) fn check_capability_consistency<P>(
    provider: &P,
    identity: ContractProviderIdentity<'_>,
    file: NameText<'_>,
    sample: ByteSlice<'_>,
    storage: &mut P::Storage,
) where
    P: SyntaxTreeProviderServicePort,
{
    let sample_bytes: &[u8] = sample.into();
    let source_len = visitors::checked_source_len(Count(sample_bytes.len()));
    let mut consumer = CapabilityCheckConsumerService {
        identity,
        capabilities: provider.capabilities(),
        source_len,
        visited_nodes: ContractNodeCount(0_usize),
    };
    let status = P::Session::from((
        provider,
        TreeSessionContext {
            consumer: &mut consumer,
            storage,
        },
    ))
    .open_tree(file, sample);
    assert_eq!(
        status,
        Ok(SyntaxAcceptance::Accepted),
        "provider {} failed to open capability consistency sample",
        identity.0
    );
    assert!(
        consumer.visited_nodes.0 >= 1_usize,
        "provider {} capability consistency sample visited zero nodes",
        identity.0
    );
}

/// Minimal full-preorder consumer used inside `check_deep_nesting_probe`.
struct DeepNestingConsumerService {
    source_len: SourceLength,
    nodes: ContractNodeCount,
    enters: VisitCount,
    leaves: VisitCount,
}

/// Bound walk session for [`DeepNestingConsumerService`].
struct DeepNestingWalkService<'a, T>(&'a mut DeepNestingConsumerService, &'a T);

impl<'a, T> From<(&'a mut DeepNestingConsumerService, &'a T)> for DeepNestingWalkService<'a, T> {
    fn from((consumer, tree): (&'a mut DeepNestingConsumerService, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DeepNestingConsumerService {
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
        = DeepNestingWalkService<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalkService
    where
        Self: 'a;
}

/// Preorder visitor enforcing balanced traversal and in-bounds spans under bounded stack.
struct DeepNestingVisitorService<'a, Node> {
    out: &'a mut DeepNestingConsumerService,
    last_node: NodeLookup<Node>,
}

impl<Node: Copy + Eq> PreorderVisitorServicePort<Node> for DeepNestingVisitorService<'_, Node> {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        visitors::assert_valid_kind(kind);
        NodeInterest::Visit
    }
    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        visitors::assert_valid_kind(kind);
        NodeInterest::Visit
    }
    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        visitors::validate_span(
            facts.span,
            self.out.source_len,
            DiagnosticLabel(SPAN_DEEP_NODE),
        );
        self.last_node = NodeLookup::Found(node);
        self.out.nodes.0 = self.out.nodes.0.saturating_add(1_usize);
        self.out.enters.0 = self.out.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }
    fn enter_ancestor(&mut self, node: Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        visitors::assert_valid_kind(kind);
        self.last_node = NodeLookup::Found(node);
        self.out.nodes.0 = self.out.nodes.0.saturating_add(1_usize);
        self.out.enters.0 = self.out.enters.0.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, node: Node) {
        self.last_node = NodeLookup::Found(node);
        self.out.leaves.0 = self.out.leaves.0.saturating_add(1_usize);
    }
    fn visit_leaf(&mut self, node: Node, facts: NodeFacts) -> Result<(), WalkError> {
        visitors::validate_span(
            facts.span,
            self.out.source_len,
            DiagnosticLabel(SPAN_DEEP_LEAF),
        );
        self.last_node = NodeLookup::Found(node);
        self.out.nodes.0 = self.out.nodes.0.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeepNestingWalkService<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = DeepNestingVisitorService {
            out: self.0,
            last_node: NodeLookup::Absent,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        let last = visitor.last_node;
        assert!(
            self.0.nodes.0 == 0_usize || matches!(last, NodeLookup::Found(_)),
            "deep-nesting visitor visited nodes without recording handle"
        );
        assert_eq!(
            self.0.enters, self.0.leaves,
            "deep nesting traversal enter/leave mismatch: enters={} leaves={}",
            self.0.enters.0, self.0.leaves.0
        );
        Ok(())
    }
}

/// Run `open_tree` and a full preorder walk on a dedicated 2 MiB stack thread.
pub(super) fn run_deep_nesting_probe<P>(
    provider: &P,
    file_name: NameText<'_>,
    source: ByteSlice<'_>,
) where
    P: SyntaxTreeProviderServicePort + Sync,
{
    let source_bytes: &[u8] = source.into();
    let source_len = visitors::checked_source_len(Count(source_bytes.len()));
    let join_outcome = std::thread::scope(|scope| {
        let Ok(handle) = Builder::new()
            .name(String::from(THREAD_DEEP_NESTING_PROBE))
            .stack_size(DEEP_NESTING_STACK_BYTES)
            .spawn_scoped(scope, move || {
                let mut storage = provider.storage();
                let mut consumer = DeepNestingConsumerService {
                    source_len,
                    nodes: ContractNodeCount(0_usize),
                    enters: VisitCount(0_usize),
                    leaves: VisitCount(0_usize),
                };
                let status = P::Session::from((
                    provider,
                    TreeSessionContext {
                        consumer: &mut consumer,
                        storage: &mut storage,
                    },
                ))
                .open_tree(file_name, source);
                let identity = provider.provider_identity();
                assert!(
                    matches!(
                        status,
                        Ok(SyntaxAcceptance::Accepted | SyntaxAcceptance::Rejected)
                    ),
                    "provider {identity} deep nesting probe returned unexpected status {status:?}"
                );
                if status == Ok(SyntaxAcceptance::Accepted) {
                    assert!(
                        consumer.nodes.0 >= 1_usize,
                        "provider {identity} accepted deep nesting input but visited zero nodes"
                    );
                }
            })
        else {
            panic!("failed to spawn 2 MiB deep-nesting probe thread");
        };
        handle.join()
    });
    if let Err(payload) = join_outcome {
        std::panic::resume_unwind(payload);
    }
}

#[cfg(test)]
#[test]
fn provider_contract_diagnostic_constants_are_non_empty() {
    assert!(
        [
            SPAN_CAPABILITY_NODE,
            SPAN_COMMENT,
            SPAN_COMMENT_BODY,
            SPAN_DEEP_LEAF,
            SPAN_DEEP_NODE,
            SPAN_NODE,
            SPAN_SCOPED_DIRECTIVE,
            SPAN_TOKEN,
            THREAD_DEEP_NESTING_PROBE,
        ]
        .iter()
        .all(|label| !label.is_empty()),
        "all diagnostic constants must be non-empty"
    );
}
