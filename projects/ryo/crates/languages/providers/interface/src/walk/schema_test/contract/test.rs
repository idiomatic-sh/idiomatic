//! Self-tests for the shared `SyntaxTreeProviderServicePort` contract harness.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TestNode(usize);

struct LineTree<'a> {
    lines: &'a [ByteSpan],
    source: &'a [u8],
}

struct LineWalk<'a, 't, V>(&'a LineTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a LineTree<'t>, &'a mut V)> for LineWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a LineTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<TestNode>> PreorderWalkServicePort for LineWalk<'_, '_, V> {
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

impl<'t> SyntaxTreeServicePort for LineTree<'t> {
    type Node = TestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = LineWalk<'a, 't, V>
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
        let span = self.lines[node.0 - 1];
        NodeFacts {
            kind: KindBits(2),
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span,
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0 {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 {
            out.0.extend((1..=self.lines.len()).map(TestNode));
        }
    }

    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, node: Self::Node, _selection: TokenSelection, out: &mut SyntaxTokenList) {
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
        let span = self.lines[node.0 - 1];
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
        Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
            &self.source[start..end],
        )))
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn comments(&self) -> &[RawComment] {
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

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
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

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

struct LineStorage(Vec<ByteSpan>);
struct LineProvider;
struct LineSession<'a, C>(&'a mut C, &'a mut LineStorage);

impl<'a, C> From<(&'a LineProvider, TreeSessionContext<'a, C, LineStorage>)>
    for LineSession<'a, C>
{
    fn from(
        (_provider, context): (&'a LineProvider, TreeSessionContext<'a, C, LineStorage>),
    ) -> Self {
        Self(context.consumer, context.storage)
    }
}

impl SyntaxTreeProviderServicePort for LineProvider {
    type Storage = LineStorage;

    fn storage(&self) -> Self::Storage {
        LineStorage(Vec::new())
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
        ProviderIdentity::from("test:line-provider")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = LineSession<'a, C>
    where
        Self: 'a;
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for LineSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let bytes: &[u8] = source.into();
        self.1.0.clear();
        self.1.0.shrink_to(256);
        let mut start = 0_usize;
        for (idx, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                self.1.0.push(ByteSpan {
                    start: u32::try_from(start).unwrap_or(u32::MAX).into(),
                    end: u32::try_from(idx).unwrap_or(u32::MAX).into(),
                });
                start = idx + 1;
            }
        }
        let tree = LineTree {
            lines: &self.1.0,
            source: bytes,
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[test]
fn line_provider_satisfies_shared_invariants() {
    contract::check_provider_invariants(
        &LineProvider,
        ProviderContractSpec {
            file: "sample.txt",
            tiny: "hello\n",
            prefix: "",
            unit: "item = 42\n",
            separator: "",
            suffix: "",
        },
    );
}

#[derive(Clone, Copy)]
enum FaultKind {
    MismatchedFactBytes,
    UnbalancedLeave,
    NonMonotonicSpans,
    StaleStorageLeak,
    IgnoredSkip,
    IgnoredInterestSkip,
}

struct FaultyTree<'a> {
    lines: &'a [ByteSpan],
    source: &'a [u8],
    fault: FaultKind,
}

struct FaultyWalk<'a, 't, V>(&'a FaultyTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a FaultyTree<'t>, &'a mut V)> for FaultyWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a FaultyTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<TestNode>> PreorderWalkServicePort for FaultyWalk<'_, '_, V> {
    fn run(self) -> Result<(), WalkError> {
        let root_facts = self.0.node(TestNode(0));
        let interested = self.1.interest(root_facts.kind) == NodeInterest::Visit
            || matches!(self.0.fault, FaultKind::IgnoredInterestSkip);
        if interested {
            let decision = self.1.enter(TestNode(0), root_facts)?;
            if decision != WalkDecision::SkipSubtree
                || matches!(self.0.fault, FaultKind::IgnoredSkip)
            {
                match self.0.fault {
                    FaultKind::NonMonotonicSpans => {
                        for idx in (1..=self.0.lines.len()).rev() {
                            self.1
                                .visit_leaf(TestNode(idx), self.0.node(TestNode(idx)))?;
                        }
                        self.1.leave(TestNode(0));
                    }
                    FaultKind::UnbalancedLeave => {
                        for idx in 1..=self.0.lines.len() {
                            self.1
                                .visit_leaf(TestNode(idx), self.0.node(TestNode(idx)))?;
                        }
                        // Deliberately omit `leave(0)`.
                    }
                    FaultKind::MismatchedFactBytes
                    | FaultKind::StaleStorageLeak
                    | FaultKind::IgnoredSkip
                    | FaultKind::IgnoredInterestSkip => {
                        for idx in 1..=self.0.lines.len() {
                            self.1
                                .visit_leaf(TestNode(idx), self.0.node(TestNode(idx)))?;
                        }
                        self.1.leave(TestNode(0));
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for FaultyTree<'t> {
    type Node = TestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FaultyWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TestNode(0)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        LineTree {
            lines: self.lines,
            source: self.source,
        }
        .node(node)
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0 {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 {
            out.0.extend((1..=self.lines.len()).map(TestNode));
        }
    }

    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        LineTree {
            lines: self.lines,
            source: self.source,
        }
        .tokens(node, selection, out);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        LineTree {
            lines: self.lines,
            source: self.source,
        }
        .fact(node, property)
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
        if matches!(self.fault, FaultKind::MismatchedFactBytes) {
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                b"WRONG".as_slice(),
            )));
        }
        let span = self.lines[node.0 - 1];
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
        Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
            &self.source[start..end],
        )))
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn comments(&self) -> &[RawComment] {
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

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        LineTree {
            lines: self.lines,
            source: self.source,
        }
        .span_tokens(node, span, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        LineTree {
            lines: self.lines,
            source: self.source,
        }
        .file_tokens(selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

struct FaultyProvider(FaultKind);
struct FaultyStorage {
    lines: Vec<ByteSpan>,
    saw_large: bool,
}
struct FaultySession<'a, C>(FaultKind, &'a mut C, &'a mut FaultyStorage);

impl<'a, C> From<(&'a FaultyProvider, TreeSessionContext<'a, C, FaultyStorage>)>
    for FaultySession<'a, C>
{
    fn from(
        (provider, context): (&'a FaultyProvider, TreeSessionContext<'a, C, FaultyStorage>),
    ) -> Self {
        Self(provider.0, context.consumer, context.storage)
    }
}

impl SyntaxTreeProviderServicePort for FaultyProvider {
    type Storage = FaultyStorage;

    fn storage(&self) -> Self::Storage {
        FaultyStorage {
            lines: Vec::new(),
            saw_large: false,
        }
    }

    fn grammar(&self) -> WalkVocabulary {
        LineProvider.grammar()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        LineProvider.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("test:faulty-provider")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FaultySession<'a, C>
    where
        Self: 'a;
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FaultySession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let bytes: &[u8] = source.into();
        self.2.lines.clear();
        let mut start = 0_usize;
        for (idx, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                self.2.lines.push(ByteSpan {
                    start: u32::try_from(start).unwrap_or(u32::MAX).into(),
                    end: u32::try_from(idx).unwrap_or(u32::MAX).into(),
                });
                start = idx + 1;
            }
        }
        if bytes.len() >= 16_384 {
            self.2.saw_large = true;
        } else if matches!(self.0, FaultKind::StaleStorageLeak)
            && self.2.saw_large
            && let Some(first) = self.2.lines.first().copied()
        {
            // Leak an extra duplicate node only when reusing Storage after a large file.
            self.2.lines.push(first);
        } else {
            // Normal tiny file without fault injection.
        }
        let tree = FaultyTree {
            lines: &self.2.lines,
            source: bytes,
            fault: self.0,
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

fn faulty_spec() -> ProviderContractSpec<'static> {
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
#[should_panic(expected = "disagreed with fact(StaticName)")]
fn rejects_mismatched_with_fact_bytes() {
    contract::check_provider_invariants(
        &FaultyProvider(FaultKind::MismatchedFactBytes),
        faulty_spec(),
    );
}

#[test]
#[should_panic(expected = "unclosed enter() frames")]
fn rejects_unbalanced_enter_leave() {
    contract::check_provider_invariants(&FaultyProvider(FaultKind::UnbalancedLeave), faulty_spec());
}

#[test]
#[should_panic(expected = "non-monotonic span.start")]
fn rejects_non_monotonic_preorder_spans() {
    contract::check_provider_invariants(
        &FaultyProvider(FaultKind::NonMonotonicSpans),
        faulty_spec(),
    );
}

#[test]
#[should_panic(expected = "reused Storage node count disagreed with fresh Storage")]
fn rejects_stale_storage_leak_across_large_to_tiny() {
    contract::check_provider_invariants(
        &FaultyProvider(FaultKind::StaleStorageLeak),
        faulty_spec(),
    );
}

#[test]
#[should_panic(expected = "ignored WalkDecision::SkipSubtree at root")]
fn rejects_ignored_walk_decision_skip() {
    contract::check_provider_invariants(&FaultyProvider(FaultKind::IgnoredSkip), faulty_spec());
}

#[test]
#[should_panic(expected = "ignored NodeInterest::SkipSubtree at root")]
fn rejects_ignored_node_interest_skip() {
    contract::check_provider_invariants(
        &FaultyProvider(FaultKind::IgnoredInterestSkip),
        faulty_spec(),
    );
}
