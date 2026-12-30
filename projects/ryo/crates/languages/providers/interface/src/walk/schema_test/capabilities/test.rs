//! Tests for exhaustive capability self-consistency checks and `check_deep_nesting_probe`.

use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FlowRegion, RawComment, SyntaxValue,
};
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, DirectiveEffect, DirectiveTarget,
    FieldChild, FileSemanticSummary, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator,
    OperatorTag, SEMANTIC_SUMMARY_EMPTY, ScopedDirective, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
    TokenSignificance, WalkDecision,
};
use crate::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use crate::walk::concepts::syntax_tree_provider::schema_test::{
    self as contract, ProviderContractSpec,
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
use instrumentation::Off;

#[derive(Clone, Copy)]
enum CapFault {
    Clean,
    SupportedReturnsUnsupported,
    UnsupportedReturnsOk,
    ExpressionKeyBytesMismatch,
    BindingRootMissingSummary,
    DirectiveSpanOutOfBounds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TestNode(usize);

struct CapTree<'a> {
    lines: &'a [ByteSpan],
    source: &'a [u8],
    fault: CapFault,
}

struct CapWalk<'a, 't, V>(&'a CapTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a CapTree<'t>, &'a mut V)> for CapWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a CapTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<TestNode>> PreorderWalkServicePort for CapWalk<'_, '_, V> {
    fn run(self) -> Result<(), WalkError> {
        let root_facts = self.0.node(TestNode(0_usize));
        if self.1.interest(root_facts.kind) == NodeInterest::Visit
            && self.1.enter(TestNode(0_usize), root_facts)? != WalkDecision::SkipSubtree
        {
            for idx in 1_usize..=self.0.lines.len() {
                self.1
                    .visit_leaf(TestNode(idx), self.0.node(TestNode(idx)))?;
            }
            self.1.leave(TestNode(0_usize));
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for CapTree<'t> {
    type Node = TestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = CapWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TestNode(0_usize)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        if node.0 == 0_usize {
            let end = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
            return NodeFacts {
                kind: KindBits(1_u16),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: 0_u32.into(),
                    end: end.into(),
                },
            };
        }
        NodeFacts {
            kind: KindBits(2_u16),
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: self.lines[node.0 - 1_usize],
        }
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::StaticName {
            if node.0 == 0_usize {
                return Ok(SyntaxFactBytes::Absent);
            }
            let span = self.lines[node.0 - 1_usize];
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                &self.source[start..end],
            )))
        } else if property == SyntaxProperty::ExpressionKey {
            if node.0 == 0_usize || matches!(self.fault, CapFault::ExpressionKeyBytesMismatch) {
                return Ok(SyntaxFactBytes::Absent);
            }
            let span = self.lines[node.0 - 1_usize];
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                &self.source[start..end],
            )))
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0_usize {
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
        if node.0 == 0_usize {
            out.0.extend((1_usize..=self.lines.len()).map(TestNode));
        }
    }

    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}

    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, node: Self::Node, _: TokenSelection, out: &mut SyntaxTokenList) {
        if node.0 > 0_usize {
            out.0.push(SyntaxToken {
                kind: KindBits(3_u16),
                field: FieldCode::NO_FIELD,
                span: self.lines[node.0 - 1_usize],
                significance: TokenSignificance::Significant,
            });
        }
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

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName {
            if node.0 == 0_usize {
                return Ok(SyntaxValue::Absent);
            }
            let span = self.lines[node.0 - 1_usize];
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            Ok(SyntaxValue::Text(
                String::from_utf8_lossy(&self.source[start..end])
                    .as_ref()
                    .into(),
            ))
        } else if property == SyntaxProperty::ExpressionKey {
            if matches!(self.fault, CapFault::SupportedReturnsUnsupported) {
                return Err(WalkError::Unsupported);
            }
            if node.0 == 0_usize {
                return Ok(SyntaxValue::Absent);
            }
            let span = self.lines[node.0 - 1_usize];
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            Ok(SyntaxValue::Expression(ExpressionKey {
                shape: String::from_utf8_lossy(&self.source[start..end]).into(),
                literals: Box::new([]),
            }))
        } else if property == SyntaxProperty::NumericRadix
            && matches!(self.fault, CapFault::UnsupportedReturnsOk)
        {
            Ok(SyntaxValue::Absent)
        } else {
            Err(WalkError::Unsupported)
        }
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

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Raised
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        let len = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
        let end = if matches!(self.fault, CapFault::DirectiveSpanOutOfBounds) {
            len.saturating_add(10_u32)
        } else {
            len
        };
        out.0.push(ScopedDirective {
            scope: ByteSpan {
                start: 0_u32.into(),
                end: end.into(),
            },
            target: DirectiveTarget::AllWarnings,
            effect: DirectiveEffect::Suppress,
        });
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        if matches!(self.fault, CapFault::BindingRootMissingSummary) {
            FileSemanticSummary::Unsupported
        } else {
            FileSemanticSummary::Supported(SEMANTIC_SUMMARY_EMPTY)
        }
    }

    fn binding_nodes(&self, _: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        if !self.lines.is_empty() {
            out.0.push(TestNode(1_usize));
        }
    }

    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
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

struct CapStorage(Vec<ByteSpan>);
struct CapProvider(CapFault);
struct CapSession<'a, C>(CapFault, &'a mut C, &'a mut CapStorage);

impl<'a, C> From<(&'a CapProvider, TreeSessionContext<'a, C, CapStorage>)> for CapSession<'a, C> {
    fn from((provider, context): (&'a CapProvider, TreeSessionContext<'a, C, CapStorage>)) -> Self {
        Self(provider.0, context.consumer, context.storage)
    }
}

impl SyntaxTreeProviderServicePort for CapProvider {
    type Storage = CapStorage;

    fn storage(&self) -> Self::Storage {
        CapStorage(Vec::new())
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("root"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY
                | SyntaxProperty::StaticName
                | SyntaxProperty::ExpressionKey,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::ScopedAttributes,
            binding_root_axis: BindingRootSupport::Supported,
        }
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("test:cap-provider")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CapSession<'a, C>
    where
        Self: 'a;
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for CapSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let bytes: &[u8] = source.into();
        self.2.0.clear();
        self.2.0.shrink_to(256_usize);
        let mut start = 0_usize;
        for (idx, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                self.2.0.push(ByteSpan {
                    start: u32::try_from(start).unwrap_or(u32::MAX).into(),
                    end: u32::try_from(idx).unwrap_or(u32::MAX).into(),
                });
                start = idx + 1_usize;
            }
        }
        let tree = CapTree {
            lines: &self.2.0,
            source: bytes,
            fault: self.0,
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

fn cap_spec() -> ProviderContractSpec<'static> {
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
fn self_consistent_provider_passes_all_capability_checks() {
    contract::check_provider_invariants(&CapProvider(CapFault::Clean), cap_spec());
}

#[test]
#[should_panic(expected = "advertised ExpressionKey as Supported")]
fn rejects_supported_property_returning_unsupported() {
    contract::check_provider_invariants(
        &CapProvider(CapFault::SupportedReturnsUnsupported),
        cap_spec(),
    );
}

#[test]
#[should_panic(expected = "marked NumericRadix as Unsupported")]
fn rejects_unsupported_property_returning_ok() {
    contract::check_provider_invariants(&CapProvider(CapFault::UnsupportedReturnsOk), cap_spec());
}

#[test]
#[should_panic(expected = "fact_bytes(ExpressionKey) returned Absent")]
fn rejects_expression_key_with_fact_bytes_mismatch() {
    contract::check_provider_invariants(
        &CapProvider(CapFault::ExpressionKeyBytesMismatch),
        cap_spec(),
    );
}

#[test]
#[should_panic(expected = "advertises binding_root_axis=Supported")]
fn rejects_binding_root_without_supported_summary() {
    contract::check_provider_invariants(
        &CapProvider(CapFault::BindingRootMissingSummary),
        cap_spec(),
    );
}

#[test]
#[should_panic(expected = "scoped_directive span")]
fn rejects_out_of_bounds_scoped_directive_span() {
    contract::check_provider_invariants(
        &CapProvider(CapFault::DirectiveSpanOutOfBounds),
        cap_spec(),
    );
}

#[test]
fn deep_nesting_probe_runs_on_2mib_stack_for_128kib_input() {
    let deep_input = "a\n".repeat(70_000_usize);
    assert!(deep_input.len() >= 131_072_usize);
    contract::check_deep_nesting_probe(
        &CapProvider(CapFault::Clean),
        NameText::from("deep.txt"),
        ByteSlice::from(deep_input.as_bytes()),
    );
}
