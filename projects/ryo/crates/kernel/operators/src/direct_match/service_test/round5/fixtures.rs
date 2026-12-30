//! Shared counting syntax-tree provider fixture for Round 5 tests.

#![cfg(test)]

use super::super::harness::fixtures::{self as harness, FixtureNode, TestPreorderWalk};
use instrumentation::Off;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup,
    NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken,
    TokenKindMasks, TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use std::cell::Cell;

/// Counting syntax tree provider for Round 5 correctness and complexity regressions.
pub(in super::super) struct Round5Provider {
    pub(in super::super) nodes: Vec<FixtureNode>,
    pub(in super::super) tokens: Vec<(usize, SyntaxToken)>,
    pub(in super::super) static_name: &'static str,
    pub(in super::super) fact_calls: Cell<usize>,
}

fn token_matches(tok: SyntaxToken, selection: TokenSelection) -> bool {
    match selection {
        TokenSelection::All => true,
        TokenSelection::SignificantOnly => tok.significance == TokenSignificance::Significant,
        TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
    }
}

struct Round5Tree<'a>(&'a Round5Provider);

impl SyntaxTreeServicePort for Round5Tree<'_> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn is_leaf(&self, node: usize) -> Flag {
        if self.0.nodes[node].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: usize) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _node: usize, _field: FieldCode) -> FieldChild<usize> {
        FieldChild::Multiple
    }
    fn node(&self, node: usize) -> NodeFacts {
        self.0.nodes[node].facts
    }
    fn node_kind(&self, node: usize) -> KindBits {
        self.0.nodes[node].facts.kind
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: usize, out: &mut Vec<usize>) {
        out.extend_from_slice(&self.0.nodes[node].children);
    }
    fn field_children(&self, node: usize, field: FieldCode, out: &mut Vec<usize>) {
        for &child in &self.0.nodes[node].children {
            if self.0.nodes[child].facts.field == field {
                out.push(child);
            }
        }
    }
    fn tokens(&self, node: usize, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        out.extend(
            self.0
                .tokens
                .iter()
                .filter(|&&(owner, tok)| owner == node && token_matches(tok, selection))
                .map(|&(_, tok)| tok),
        );
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        out.extend(
            self.0
                .tokens
                .iter()
                .filter(|&&(_, tok)| token_matches(tok, selection))
                .map(|&(_, tok)| tok),
        );
    }
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.0.tokens.iter().any(|(_, tok)| tok.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn fact(&self, _node: usize, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        if property == SyntaxProperty::StaticName && !self.0.static_name.is_empty() {
            return Ok(SyntaxValue::Text(self.0.static_name.into()));
        }
        Ok(SyntaxValue::Absent)
    }
    fn token_fact(
        &self,
        _owner: usize,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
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
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<usize>) {}
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        node: usize,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        harness::test_fact_bytes(self, node, property)
    }
}

pub(in super::super) struct Round5Session<'a, C>(&'a Round5Provider, &'a mut C);

impl<'a, C> From<(&'a Round5Provider, TreeSessionContext<'a, C, ()>)> for Round5Session<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a Round5Provider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for Round5Session<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = Round5Tree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for Round5Provider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = Round5Session<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-round5-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}
