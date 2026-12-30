//! Deterministic telemetry-probe tests for `check_provider_invariants_with_probe`.

use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance, WalkDecision,
};
use crate::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use crate::walk::concepts::syntax_tree_provider::schema_test::{
    self as contract, ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
};
use crate::walk::concepts::syntax_tree_provider::types::{ProviderIdentity, TreeSessionContext};
use crate::walk::concepts::token_collector;
use crate::walk::concepts::token_collector::interface::TokenCollectorServicePort as _;
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use crate::{
    BindingRootSupport, BindingTargetSource, ByteSpan, DirectiveSupport, EscapeIntroducers,
    FieldCode, Flag, KindBits, MultiValuedFields, NameText, Offset, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
    SyntaxPropertyMask,
};
use core::sync::atomic::{AtomicUsize, Ordering};
use instrumentation::Off;

fn bump(counter: &AtomicUsize) {
    let prev = counter.fetch_add(1_usize, Ordering::Relaxed);
    assert!(prev < usize::MAX);
}

#[derive(Clone, Copy)]
enum ProbeMode {
    Clean,
    EagerLazyPass,
    UnboundedRetention,
    MonotonicGrowth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TestNode(usize);

struct ProbedTree<'a> {
    lines: &'a [ByteSpan],
    source: &'a [u8],
    lazy_calls: &'a AtomicUsize,
}

struct ProbedWalk<'a, 't, V>(&'a ProbedTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a ProbedTree<'t>, &'a mut V)> for ProbedWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a ProbedTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<TestNode>> PreorderWalkServicePort for ProbedWalk<'_, '_, V> {
    fn run(self) -> Result<(), WalkError> {
        let root_facts = self.0.node(TestNode(0));
        if self.1.interest(root_facts.kind) == NodeInterest::Visit
            && self.1.enter(TestNode(0), root_facts)? != WalkDecision::SkipSubtree
        {
            for idx in 1..=self.0.lines.len() {
                self.1
                    .visit_leaf(TestNode(idx), self.0.node(TestNode(idx)))?;
            }
            self.1.leave(TestNode(0));
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for ProbedTree<'t> {
    type Node = TestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ProbedWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TestNode(0)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        if node.0 == 0 {
            let end = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
            return NodeFacts {
                kind: KindBits(1),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: 0_u32.into(),
                    end: end.into(),
                },
            };
        }
        NodeFacts {
            kind: KindBits(2),
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: self.lines[node.0 - 1],
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0 {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 {
            out.0.extend((1..=self.lines.len()).map(TestNode));
        }
    }

    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}

    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, node: Self::Node, _: TokenSelection, out: &mut SyntaxTokenList) {
        bump(self.lazy_calls);
        if node.0 > 0 {
            out.0.push(SyntaxToken {
                kind: KindBits(3),
                field: FieldCode::NO_FIELD,
                span: self.lines[node.0 - 1],
                significance: TokenSignificance::Significant,
            });
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property != SyntaxProperty::StaticName {
            return Err(WalkError::Unsupported);
        }
        if node.0 == 0 {
            return Ok(SyntaxValue::Absent);
        }
        let span = self.lines[node.0 - 1];
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
        Ok(SyntaxValue::Text(
            String::from_utf8_lossy(&self.source[start..end])
                .as_ref()
                .into(),
        ))
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property != SyntaxProperty::StaticName {
            return Err(WalkError::Unsupported);
        }
        if node.0 == 0 {
            return Ok(SyntaxFactBytes::Absent);
        }
        bump(self.lazy_calls);
        let span = self.lines[node.0 - 1];
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
        Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
            &self.source[start..end],
        )))
    }

    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Raised
    }

    fn comments(&self) -> &[RawComment] {
        bump(self.lazy_calls);
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}

    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        token_collector::factory::new(Off, self).collect_span_tokens(node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        token_collector::factory::new(Off, self).collect_file_tokens(selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

struct ProbedStorage {
    lines: Vec<ByteSpan>,
    leaked_bytes: usize,
}

struct ProbedProvider {
    mode: ProbeMode,
    lazy_calls: AtomicUsize,
}

impl ProbedProvider {
    fn new(mode: ProbeMode) -> Self {
        Self {
            mode,
            lazy_calls: AtomicUsize::new(0_usize),
        }
    }
}

struct ProbedSession<'a, C>(&'a ProbedProvider, &'a mut C, &'a mut ProbedStorage);

impl<'a, C> From<(&'a ProbedProvider, TreeSessionContext<'a, C, ProbedStorage>)>
    for ProbedSession<'a, C>
{
    fn from(
        (provider, context): (&'a ProbedProvider, TreeSessionContext<'a, C, ProbedStorage>),
    ) -> Self {
        Self(provider, context.consumer, context.storage)
    }
}

impl SyntaxTreeProviderServicePort for ProbedProvider {
    type Storage = ProbedStorage;

    fn storage(&self) -> Self::Storage {
        ProbedStorage {
            lines: Vec::new(),
            leaked_bytes: 0_usize,
        }
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("root"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY | SyntaxProperty::StaticName,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::MayBeSynthetic,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("test:probed-provider")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ProbedSession<'a, C>
    where
        Self: 'a;
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ProbedSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let bytes: &[u8] = source.into();
        if matches!(self.0.mode, ProbeMode::EagerLazyPass) {
            bump(&self.0.lazy_calls);
        }
        self.2.lines.clear();
        if !matches!(self.0.mode, ProbeMode::UnboundedRetention) {
            self.2.lines.shrink_to(256_usize);
        }
        let mut start = 0_usize;
        for (idx, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                self.2.lines.push(ByteSpan {
                    start: u32::try_from(start).unwrap_or(u32::MAX).into(),
                    end: u32::try_from(idx).unwrap_or(u32::MAX).into(),
                });
                start = idx + 1_usize;
            }
        }
        if matches!(self.0.mode, ProbeMode::MonotonicGrowth) && bytes.len() < 100_usize {
            self.2.leaked_bytes = self.2.leaked_bytes.saturating_add(64_usize);
        }
        let tree = ProbedTree {
            lines: &self.2.lines,
            source: bytes,
            lazy_calls: &self.0.lazy_calls,
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        if !matches!(self.0.mode, ProbeMode::UnboundedRetention) {
            self.2.lines.clear();
            self.2.lines.shrink_to(256_usize);
        }
        Ok(SyntaxAcceptance::Accepted)
    }
}

struct LineProbe<'a>(&'a AtomicUsize, usize);

impl ProviderTelemetryProbe<ProbedStorage> for LineProbe<'_> {
    fn sample(&self, storage: &ProbedStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: storage
                .lines
                .capacity()
                .saturating_mul(size_of::<ByteSpan>())
                .saturating_add(storage.leaked_bytes),
            lazy_pass_calls: self.0.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.1
    }
}

fn spec() -> ProviderContractSpec<'static> {
    ProviderContractSpec {
        file: "sample.txt",
        tiny: "hello\n",
        prefix: "",
        unit: "item = 42\n",
        separator: "",
        suffix: "",
    }
}

#[test]
fn clean_provider_passes_deterministic_laziness_and_retention_probe() {
    let provider = ProbedProvider::new(ProbeMode::Clean);
    let probe = LineProbe(&provider.lazy_calls, 256_usize * size_of::<ByteSpan>());
    contract::check_provider_invariants_with_probe(&provider, spec(), &probe);
}

#[test]
#[should_panic(expected = "eagerly triggered lazy passes")]
fn probe_rejects_eager_lazy_pass_during_minimal_or_skip_open() {
    let provider = ProbedProvider::new(ProbeMode::EagerLazyPass);
    let probe = LineProbe(&provider.lazy_calls, 256_usize * size_of::<ByteSpan>());
    contract::check_provider_invariants_with_probe(&provider, spec(), &probe);
}

#[test]
#[should_panic(expected = "exceeding cap")]
fn probe_rejects_unbounded_retained_storage_capacity() {
    let provider = ProbedProvider::new(ProbeMode::UnboundedRetention);
    let probe = LineProbe(&provider.lazy_calls, 256_usize * size_of::<ByteSpan>());
    contract::check_provider_invariants_with_probe(&provider, spec(), &probe);
}

#[test]
#[should_panic(expected = "retained storage grew across large->tiny cycles")]
fn probe_rejects_monotonic_storage_growth_across_cycles() {
    let provider = ProbedProvider::new(ProbeMode::MonotonicGrowth);
    let probe = LineProbe(&provider.lazy_calls, 65_536_usize);
    contract::check_provider_invariants_with_probe(&provider, spec(), &probe);
}
