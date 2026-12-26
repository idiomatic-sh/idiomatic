//! Shared read-only syntax-tree fixture, policy stub, and pack builders for external tests and replays.

use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FileFlow, FlowBlock, FlowEnd, FlowRegion, FlowSite, RawComment, ScopedAnnotation,
    SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, NodeFacts, NodeInterest, NodeLookup, NodeOperator,
    OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection, TokenSignificance,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, GrammarClosure, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};
use ryo_operators::direct_walk::concepts::file_walker;
use ryo_operators::direct_walk::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use ryo_operators::direct_walk::interface::DirectWalkServicePort as _;
use ryo_operators::direct_walk::schema::{ChildPreload, FileSelection, WalkAction};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchPlan, StructuralMatch, StructuralTest,
};
use ryo_ryoql::pattern::types::{InstructionSelector, OccurrenceTest, PathQuery, WitnessSelection};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Production kind for the synthetic file root.
pub(crate) const KIND_ROOT: KindBits = KindBits(0);
/// Production kind for the synthetic call expression child.
pub(crate) const KIND_CALL: KindBits = KindBits(1);
/// Lexical token kind for the synthetic identifier token.
pub(crate) const KIND_IDENT: KindBits = KindBits(2);

/// Always-publish policy stub for external contract and replay suites.
#[derive(Default)]
pub(crate) struct PublishPolicy;

impl PolicyServicePort for PublishPolicy {
    type Facts = ();

    fn prepare(
        &self,
        _source: ByteSlice<'_>,
        _annotations: &[ScopedAnnotation],
        _facts: &mut Self::Facts,
    ) {
    }

    fn decide(&self, _facts: &Self::Facts, _request: SuppressionRequest<'_>) -> Disposition {
        Disposition::Publish
    }
}

/// One node stored in `FixtureProvider`.
#[derive(Clone)]
pub(crate) struct FixtureNode {
    pub(crate) facts: NodeFacts,
    pub(crate) children: Vec<usize>,
}

/// Minimal deterministic syntax-tree provider exposing a 2-node tree with one lexical token.
pub(crate) struct FixtureProvider {
    pub(crate) nodes: Vec<FixtureNode>,
    pub(crate) tokens: Vec<(usize, SyntaxToken)>,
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

/// Borrowed read-only syntax tree over `FixtureProvider`.
pub(crate) struct FixtureTree<'a>(&'a FixtureProvider);

/// Bound preorder traversal over `FixtureTree`.
pub(crate) struct FixturePreorderWalk<'a, 't, V>(&'a FixtureTree<'t>, &'a mut V);

impl<'a, 't, V> From<(&'a FixtureTree<'t>, &'a mut V)> for FixturePreorderWalk<'a, 't, V> {
    fn from((tree, visitor): (&'a FixtureTree<'t>, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort
    for FixturePreorderWalk<'_, '_, V>
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(self.0.root(), false)];
        let mut kids = Vec::new();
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
                    let ok = self.1.enter(node, facts)? == WalkDecision::Descend;
                    if ok && leaf == Flag::Lowered {
                        stack.push((node, true));
                    }
                    ok && leaf == Flag::Lowered
                }
            };
            if descend {
                kids.clear();
                self.0.children(node, &mut kids);
                for &child in kids.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

impl<'t> SyntaxTreeServicePort for FixtureTree<'t> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FixturePreorderWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node].children.is_empty() {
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
        self.0.nodes[node].facts
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        out.extend_from_slice(&self.0.nodes[node].children);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        for &child in &self.0.nodes[node].children {
            if self.0.nodes[child].facts.field == field {
                out.push(child);
            }
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        for &(owner, tok) in &self.0.tokens {
            if owner == node {
                let keep = match selection {
                    TokenSelection::All => true,
                    TokenSelection::SignificantOnly => {
                        tok.significance == TokenSignificance::Significant
                    }
                    TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                };
                if keep {
                    out.push(tok);
                }
            }
        }
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn semantic_edge(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _track_ancestors: Flag,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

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

impl<'a, C> From<(&'a FixtureProvider, &'a mut C, &'a mut ())> for FixtureSession<'a, C> {
    fn from((provider, consumer, ()): (&'a FixtureProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FixtureSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _flow: FlowDemand,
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

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

/// Counting preorder visitor for `direct_walk` contract and replay verification.
pub(crate) struct CountingVisitor {
    pub(crate) selection: FileSelection,
    pub(crate) visited: Rc<Cell<usize>>,
}

/// Default parse selection for `direct_walk` tests and replays.
pub(crate) const fn parse_selection() -> FileSelection {
    FileSelection::Parse(TokenDemand::NodesOnly, FlowDemand::Dormant)
}

pub(crate) struct CountingSession<'a, T>(&'a mut CountingVisitor, &'a T);

impl<'a, T> From<(&'a mut CountingVisitor, &'a T)> for CountingSession<'a, T> {
    fn from((visitor, tree): (&'a mut CountingVisitor, &'a T)) -> Self {
        Self(visitor, tree)
    }
}

impl WalkVisitorServicePort for CountingVisitor {
    fn enter_directory(&mut self, _directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(self.selection)
    }

    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = CountingSession<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> NodeVisitorServicePort<T::Node> for CountingSession<'_, T> {
    fn preload_children(&self, _kind: KindBits) -> ChildPreload {
        ChildPreload::Skip
    }

    fn visit(&mut self, _step: VisitStep<'_, T::Node>) -> Result<WalkAction, WalkError> {
        let root = self.1.root();
        debug_assert_eq!(self.1.node(root).kind, KIND_ROOT);
        self.0.visited.set(self.0.visited.get() + 1);
        Ok(WalkAction::Descend)
    }

    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Build a 2-plan pack exercising both node-root (`trie_dispatch`, `fast_gate`, `matcher`) and token-root (`token_roots`) execution.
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

/// Build a minimal single-block `FileFlow` graph and `PathQuery` for `flow_reachability` replay.
pub(crate) fn build_sample_flow() -> (FileFlow, PathQuery, ByteSpan) {
    let owner = ByteSpan {
        start: Offset(0),
        end: Offset(12),
    };
    let witness = ByteSpan {
        start: Offset(6),
        end: Offset(7),
    };
    let flow = FileFlow {
        sites: vec![
            FlowSite {
                kind: "action",
                operator: "",
                span: ByteSpan {
                    start: Offset(2),
                    end: Offset(3),
                },
                parent: Count(0),
                ordinal: Count(0),
                block: Count(0),
            },
            FlowSite {
                kind: "action",
                operator: "",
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
    let query = PathQuery::Count(
        OccurrenceTest::Repeated,
        vec![InstructionSelector {
            kinds: vec!["action".to_owned().into()],
            operators: BTreeMap::new(),
            selection: WitnessSelection::All,
        }],
    );
    (flow, query, owner)
}

/// Execute `direct_walk` on `FixtureProvider` with injected recorders, returning visited node count.
pub(crate) fn run_direct_walk(
    provider: FixtureProvider,
    source: &[u8],
    selection: FileSelection,
    walk_kit: impl Instruments,
    file_kit: impl Instruments,
) -> Result<(usize, usize), WalkError> {
    let visited = Rc::new(Cell::new(0));
    let walker = file_walker::factory::new(
        CountingVisitor {
            selection,
            visited: Rc::clone(&visited),
        },
        file_kit,
    );
    let mut direct = ryo_operators::direct_walk::factory::new(provider, walker, walk_kit);
    let acceptance = direct.walk_file(NameText::from("sample.rs"), ByteSlice::from(source))?;
    debug_assert_eq!(acceptance, SyntaxAcceptance::Accepted);
    Ok((visited.get(), 1))
}
