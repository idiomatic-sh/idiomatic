//! Shared read-only syntax-tree fixture, policy stub, and pack builders for external tests and replays.

use instrumentation::Off;
use ryo_language::FlowOperator;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEnd, FlowKind, FlowRegion, FlowSite, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance, WalkDecision,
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
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, GrammarClosure, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{BoundInstructionSelector, BoundPathQuery};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchPlan, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use ryo_ryoql::pattern::types::{OccurrenceTest, WitnessSelection};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::Cell;
use std::collections::BTreeMap;

/// Production kind for the synthetic file root.
pub(crate) const KIND_ROOT: KindBits = KindBits(0);
/// Production kind for the synthetic call expression child.
pub(crate) const KIND_CALL: KindBits = KindBits(1);
/// Lexical token kind for the synthetic identifier token.
pub(crate) const KIND_IDENT: KindBits = KindBits(2);

/// One node stored in `FixtureProvider`.
#[derive(Clone)]
pub(crate) struct FixtureNode {
    /// Static node facts for this fixture node.
    pub(crate) facts: NodeFacts,
    /// Indices of direct child nodes in `FixtureProvider::nodes`.
    pub(crate) children: Vec<usize>,
}

/// Minimal deterministic syntax-tree provider exposing a 2-node tree with one lexical token.
pub(crate) struct FixtureProvider {
    /// Arena of fixture AST nodes.
    pub(crate) nodes: Vec<FixtureNode>,
    /// `(owner_node, token)` pairs exposed via `SyntaxTreeServicePort::tokens`.
    pub(crate) tokens: Vec<(usize, SyntaxToken)>,
    /// Counter recording how many times `open_tree` ran.
    pub(crate) parses: Cell<usize>,
}

impl FixtureProvider {
    /// Build a 2-node tree (`KIND_ROOT` -> `KIND_CALL` owning one `KIND_IDENT` token) covering `source`.
    pub(crate) fn for_source(source: &[u8]) -> Self {
        let end = Offset(u32::try_from(source.len()).unwrap_or(0));
        let span = ByteSpan {
            start: Offset(0),
            end,
        };
        let root = FixtureNode {
            facts: NodeFacts {
                kind: KIND_ROOT,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span,
            },
            children: vec![1],
        };
        let call = FixtureNode {
            facts: NodeFacts {
                kind: KIND_CALL,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span,
            },
            children: Vec::new(),
        };
        let token = SyntaxToken {
            kind: KIND_IDENT,
            field: FieldCode::NO_FIELD,
            span,
            significance: TokenSignificance::Significant,
        };
        Self {
            nodes: vec![root, call],
            tokens: vec![(1, token)],
            parses: Cell::new(0),
        }
    }
}

/// Opaque node handle for `FixtureTree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FixtureNodeId(pub(crate) usize);

/// Borrowed read-only syntax tree over `FixtureProvider`.
pub(crate) struct FixtureTree<'a>(&'a FixtureProvider);

/// Bound preorder traversal over `FixtureTree`.
pub(crate) struct FixturePreorderWalk<'a, 't, V>(&'a FixtureTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a FixtureTree<'t>, &'a mut V)> for FixturePreorderWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a FixtureTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<FixtureNodeId>> PreorderWalkServicePort
    for FixturePreorderWalk<'_, '_, V>
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(self.0.root(), false)];
        let mut kids = NodeList(Vec::new());
        while let Some((node, leaving)) = stack.pop() {
            if leaving {
                self.1.leave(node);
                continue;
            }
            let facts = self.0.node(node);
            let leaf = self.0.is_leaf(node);
            let descend = match self.1.interest(facts.kind) {
                NodeInterest::SkipSubtree => false,
                NodeInterest::DescendOnly => leaf == Flag::Lowered,
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => false,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    self.1.visit_leaf(node, facts)?;
                    false
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let ok = self.1.enter(node, facts)? != WalkDecision::SkipSubtree;
                    if ok && leaf == Flag::Lowered {
                        stack.push((node, true));
                    }
                    ok && leaf == Flag::Lowered
                }
            };
            if descend {
                kids.0.clear();
                self.0.children(node, &mut kids);
                for &child in kids.0.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for FixtureTree<'t> {
    type Node = FixtureNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FixturePreorderWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FixtureNodeId(0)
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self
            .0
            .nodes
            .get(node.0)
            .is_none_or(|entry| entry.children.is_empty())
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.0.nodes.get(node.0).map_or(
            NodeFacts {
                kind: KIND_ROOT,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(0),
                },
            },
            |entry| entry.facts,
        )
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if let Some(entry) = self.0.nodes.get(node.0) {
            out.0
                .extend(entry.children.iter().copied().map(FixtureNodeId));
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if let Some(entry) = self.0.nodes.get(node.0) {
            for &child in &entry.children {
                if self
                    .0
                    .nodes
                    .get(child)
                    .is_some_and(|child_entry| child_entry.facts.field == field)
                {
                    out.0.push(FixtureNodeId(child));
                }
            }
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        for &(owner, tok) in &self.0.tokens {
            if owner == node.0 {
                let keep = match selection {
                    TokenSelection::All => true,
                    TokenSelection::SignificantOnly => {
                        tok.significance == TokenSignificance::Significant
                    }
                    TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                };
                if keep {
                    out.0.push(tok);
                }
            }
        }
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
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
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        TokenCollectorServicePort::collect_file_tokens(
            &token_collector_factory::new(Off, self),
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
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.0.tokens.iter().any(|&(_, tok)| tok.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Session adapter wiring `FixtureProvider` into `SyntaxTreeProviderServicePort`.
pub(crate) struct FixtureSession<'a, C>(&'a FixtureProvider, &'a mut C);

impl<'a, C> From<(&'a FixtureProvider, TreeSessionContext<'a, C, ()>)> for FixtureSession<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a FixtureProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FixtureSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.parses.set(self.0.parses.get() + 1);
        let tree = FixtureTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for FixtureProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FixtureSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("operators-support-fixture-provider"))
    }

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }
}

/// Build a 2-plan pack exercising both node-root (`decision_dag`, `fast_gate`, `matcher`) and token-root (`token_roots`) execution.
pub(crate) fn build_sample_pack(target: &str) -> (Vec<GrammarClosure>, Vec<MatchPlan>) {
    let node_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KIND_CALL],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: vec![StructuralTest::Source(WordText::from(target.to_owned()))],
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let token_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Token,
                kinds: vec![KIND_IDENT],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: vec![StructuralTest::Source(WordText::from(target.to_owned()))],
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    (Vec::new(), vec![node_plan, token_plan])
}

/// Build a minimal single-block `FileFlow` graph and `BoundPathQuery` for `flow_reachability` replay.
pub(crate) fn build_sample_flow() -> (FileFlow, BoundPathQuery, ByteSpan) {
    let owner = ByteSpan {
        start: Offset(0),
        end: Offset(12),
    };
    let witness = ByteSpan {
        start: Offset(6),
        end: Offset(7),
    };
    let action_kind = KindBits::from(1_u16);
    let flow = FileFlow {
        sites: vec![
            FlowSite {
                kind: FlowKind::Kind(action_kind),
                operator: FlowOperator::Absent,
                span: ByteSpan {
                    start: Offset(2),
                    end: Offset(3),
                },
                parent: Count(0),
                ordinal: Count(0),
                block: Count(0),
            },
            FlowSite {
                kind: FlowKind::Kind(action_kind),
                operator: FlowOperator::Absent,
                span: witness,
                parent: Count(1),
                ordinal: Count(1),
                block: Count(0),
            },
        ],
        blocks: vec![FlowBlock {
            reachable: Flag::Raised,
            members: Vec::new(),
            instructions: vec![Count(0), Count(1)],
            edges: Vec::new(),
            end: FlowEnd::Implicit,
        }],
    };
    let query = BoundPathQuery::Count(
        OccurrenceTest::Repeated,
        vec![BoundInstructionSelector {
            kinds: vec![action_kind],
            operators: BTreeMap::new(),
            selection: WitnessSelection::All,
        }],
    );
    (flow, query, owner)
}

/// Build a `FixtureProvider` with one root node and `call_spans.len()` `KIND_CALL` children.
pub(crate) fn build_calls_provider(
    root_span: ByteSpan,
    call_spans: &[ByteSpan],
) -> FixtureProvider {
    let mut nodes = Vec::with_capacity(call_spans.len() + 1);
    let children: Vec<usize> = (1..=call_spans.len()).collect();
    nodes.push(FixtureNode {
        facts: NodeFacts {
            kind: KIND_ROOT,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: root_span,
        },
        children,
    });
    for &span in call_spans {
        nodes.push(FixtureNode {
            facts: NodeFacts {
                kind: KIND_CALL,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span,
            },
            children: Vec::new(),
        });
    }
    FixtureProvider {
        nodes,
        tokens: Vec::new(),
        parses: Cell::new(0),
    }
}

/// Build a `FixtureProvider` with one root node and `token_spans.len()` `KIND_IDENT` tokens.
pub(crate) fn build_ident_tokens_provider(
    root_span: ByteSpan,
    token_spans: &[ByteSpan],
) -> FixtureProvider {
    let tokens = token_spans
        .iter()
        .map(|&span| {
            (
                0_usize,
                SyntaxToken {
                    kind: KIND_IDENT,
                    field: FieldCode::NO_FIELD,
                    span,
                    significance: TokenSignificance::Significant,
                },
            )
        })
        .collect();
    FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KIND_ROOT,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: root_span,
            },
            children: Vec::new(),
        }],
        tokens,
        parses: Cell::new(0),
    }
}
