//! Shared synthetic fixtures and test execution helpers for `direct_match` end-to-end tests.

#![cfg(test)]

use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use super::super::super::errors::DirectCompileError;
use super::super::super::interface::DirectMatchServicePort;
use super::super::super::schema::{DirectHit, DirectProgram, FileContext};
use crate::factory as root_factory;
use crate::walk_runner;
use instrumentation::Off;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask;
use ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary, NodeFacts,
    NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirective,
    ScopedDirectiveList, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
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
    ByteSpan, FieldCode, Flag, GrammarClosure, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest, Wrapper,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use ryo_relations::table::types::Count;
use std::cell::Cell;
use std::fmt::{Display, Formatter, Result as FmtResult};

pub(in super::super) fn make_exec<P>(provider: &P) -> impl DirectMatchServicePort + '_
where
    P: SyntaxTreeProviderServicePort,
{
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, QuietKit),
        token_roots::factory::new(QuietKit),
        QuietKit,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(QuietKit),
        decision_dag::factory::new(QuietKit),
        eval,
        QuietKit,
    );
    root_factory::new(provider, runner, QuietKit)
}

/// Execute `program` against `provider` in screened mode and return surviving hits.
pub(in super::super) fn run_screened<P>(
    provider: &P,
    program: &DirectProgram,
    path: &str,
    source: &[u8],
) -> Result<Vec<DirectHit>, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut exec = make_exec(provider);
    Ok(exec
        .execute(program, FileContext::from(path), ByteSlice::from(source))?
        .hits)
}

/// Typed test execution error (zero `dyn`, zero `.expect()`).
#[derive(Debug)]
pub(in super::super) enum DirectTestError {
    /// Pack compilation failed.
    Compile(DirectCompileError),
    /// Direct execution failed.
    Walk(WalkError),
}

impl Display for DirectTestError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Compile(err) => write!(f, "compile error: {err}"),
            Self::Walk(err) => write!(f, "walk error: {err}"),
        }
    }
}

impl From<DirectCompileError> for DirectTestError {
    fn from(err: DirectCompileError) -> Self {
        Self::Compile(err)
    }
}

impl From<WalkError> for DirectTestError {
    fn from(err: WalkError) -> Self {
        Self::Walk(err)
    }
}

/// Compile and execute plans against a `FixtureProvider` without `.expect()`.
pub(in super::super) fn run_fixture_plans(
    provider: &FixtureProvider,
    grammar: &[GrammarClosure],
    plans: &[MatchPlan],
    file: &str,
    source: &[u8],
) -> Result<Vec<DirectHit>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(grammar, provider.capabilities(), plans)?;
    let mut exec = make_exec(provider);
    let outcome = exec.execute(&program, FileContext::from(file), ByteSlice::from(source))?;
    if outcome.acceptance == SyntaxAcceptance::Rejected {
        return Err(DirectTestError::Walk(WalkError::Rejected));
    }
    Ok(outcome.hits)
}

/// Quiet no-op recorder for unit tests.
#[derive(Clone, Copy)]
pub(in super::super) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Synthetic AST node stored in a tiny flat fixture tree.
#[derive(Clone)]
pub(in super::super) struct FixtureNode {
    pub(in super::super) facts: NodeFacts,
    pub(in super::super) children: Vec<usize>,
    pub(in super::super) fact_name: Option<String>,
    pub(in super::super) fact_number: Option<i64>,
}

/// Synthetic `SyntaxTreeProviderServicePort` tracking parse calls and lazy fact/comment/directive queries.
pub(in super::super) struct FixtureProvider {
    pub(in super::super) nodes: Vec<FixtureNode>,
    pub(in super::super) tokens: Vec<(usize, SyntaxToken)>,
    pub(in super::super) comments: Vec<RawComment>,
    pub(in super::super) scoped_directives: Vec<ScopedDirective>,
    pub(in super::super) acceptance: SyntaxAcceptance,
    pub(in super::super) parses: Cell<usize>,
    pub(in super::super) fact_calls: Cell<usize>,
    pub(in super::super) comment_calls: Cell<usize>,
    pub(in super::super) directive_calls: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct FixtureNodeId(pub(in super::super) usize);

#[derive(Default)]
pub(in super::super) struct FixtureStorage;

pub(in super::super) struct TestPreorderWalk<'a, T, V>(&'a T, &'a mut V);

impl<'a, T, V> From<(&'a T, &'a mut V)> for TestPreorderWalk<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<T: SyntaxTreeServicePort, V: PreorderVisitorServicePort<T::Node>> PreorderWalkServicePort
    for TestPreorderWalk<'_, T, V>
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

pub(in super::super) struct FixtureTree<'a>(pub(in super::super) &'a FixtureProvider);

impl SyntaxTreeServicePort for FixtureTree<'_> {
    type Node = FixtureNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FixtureNodeId(0)
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node.0].children.is_empty() {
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
        self.0.nodes[node.0].facts
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(FixtureNodeId),
        );
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(FixtureNodeId(child));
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

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        if matches!(
            property,
            SyntaxProperty::StaticName
                | SyntaxProperty::QualifiedName
                | SyntaxProperty::StringDecoded
        ) {
            return Ok(self.0.nodes[node.0]
                .fact_name
                .as_ref()
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.as_str().into())
                }));
        }
        if matches!(
            property,
            SyntaxProperty::NumericValue | SyntaxProperty::StringRaw
        ) {
            return Ok(self.0.nodes[node.0]
                .fact_number
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into())));
        }
        Err(WalkError::Unsupported)
    }

    fn comments(&self) -> &[RawComment] {
        self.0.comment_calls.set(self.0.comment_calls.get() + 1);
        &self.0.comments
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

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        self.0.directive_calls.set(self.0.directive_calls.get() + 1);
        out.0.extend(self.0.scoped_directives.iter().cloned());
    }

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
        Err(WalkError::Unsupported)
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

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        test_fact_bytes(self, node, property)
    }
}

pub(in super::super) const fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

pub(in super::super) fn test_fact_bytes<T>(
    tree: &T,
    node: T::Node,
    property: SyntaxProperty,
) -> Result<SyntaxFactBytes<'static>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match tree.fact(node, property)? {
        SyntaxValue::Text(text) => Ok(SyntaxFactBytes::Text(text)),
        SyntaxValue::Expression(expr) => Ok(SyntaxFactBytes::from(expr.shape.as_ref())),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => Ok(SyntaxFactBytes::Absent),
    }
}

pub(in super::super) struct FixtureLexical<'a>(pub(in super::super) &'a FixtureProvider);

impl LexicalFileServicePort for FixtureLexical<'_> {
    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        for &(_, tok) in &self.0.tokens {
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

    fn token_fact(
        &self,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.0.tokens.iter().any(|&(_, tok)| tok.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn comments(&self) -> &[RawComment] {
        self.0.comment_calls.set(self.0.comment_calls.get() + 1);
        &self.0.comments
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
}

pub(in super::super) struct FixtureSession<'a, C>(&'a FixtureProvider, &'a mut C);

impl<'a, C>
    From<(
        &'a FixtureProvider,
        TreeSessionContext<'a, C, FixtureStorage>,
    )> for FixtureSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (
            &'a FixtureProvider,
            TreeSessionContext<'a, C, FixtureStorage>,
        ),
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
        if self.0.acceptance == SyntaxAcceptance::Rejected {
            let lexical = FixtureLexical(self.0);
            C::LexicalWalk::from((&mut *self.1, &lexical)).run()?;
        } else {
            let tree = FixtureTree(self.0);
            C::Walk::from((&mut *self.1, &tree)).run()?;
        }
        Ok(self.0.acceptance)
    }
}

impl SyntaxTreeProviderServicePort for FixtureProvider {
    type Storage = FixtureStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FixtureSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        FixtureStorage
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-fixture-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        test_caps()
    }
}

pub(in super::super) fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

pub(in super::super) fn make_leaf_node(
    kind: u16,
    field: u16,
    start: u32,
    end: u32,
    name: &str,
) -> FixtureNode {
    FixtureNode {
        facts: NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset(start),
                end: Offset(end),
            },
        },
        children: vec![],
        fact_name: Some(name.to_owned()),
        fact_number: None,
    }
}

pub(in super::super) fn make_node(
    kind: u16,
    field: u16,
    start: u32,
    end: u32,
    children: Vec<usize>,
) -> FixtureNode {
    FixtureNode {
        facts: NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            tag: OperatorTag::Absent,
            span: span(start, end),
        },
        children,
        fact_name: None,
        fact_number: None,
    }
}

/// Build a small sample tree for `// disable-next-line r\neval((x));\n`.
pub(in super::super) fn sample_provider(acceptance: SyntaxAcceptance) -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 33, vec![1]),
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(0),
                    tag: OperatorTag::Kind(KindBits(9)),
                    span: span(23, 32),
                },
                children: vec![2, 3],
                fact_name: None,
                fact_number: None,
            },
            make_leaf_node(3, 1, 23, 27, "eval"),
            make_node(4, 2, 28, 31, vec![4]),
            make_leaf_node(3, 3, 29, 30, "x"),
        ],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(5),
                field: FieldCode::NO_FIELD,
                span: span(0, 22),
                significance: TokenSignificance::Trivia,
            },
        )],
        comments: vec![RawComment {
            span: span(0, 22),
            body: span(2, 22),
        }],
        scoped_directives: Vec::new(),
        acceptance,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

pub(in super::super) fn eval_call_plan(file_regex: &str, suppression: EmissionPolicy) -> MatchPlan {
    let callee = StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(3)],
        tests: vec![StructuralTest::Source(WordText::from("eval".to_owned()))],
        edges: vec![],
        capture: CaptureMode::Operand(Count(1)),
    };
    let unwrapped_arg = StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(3)],
        tests: vec![],
        edges: vec![],
        capture: CaptureMode::Operand(Count(2)),
    };
    let root = StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(2)],
        tests: vec![StructuralTest::Tag(vec![KindBits(9)])],
        edges: vec![
            StructuralEdge {
                navigation: Navigation::Field(FieldCode(1)),
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: callee,
            },
            StructuralEdge {
                navigation: Navigation::Field(FieldCode(2)),
                through: EdgePath::Through(Wrapper {
                    kind: KindBits(4),
                    field: FieldCode(3),
                }),
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: unwrapped_arg,
            },
        ],
        capture: CaptureMode::Project,
    };
    MatchPlan {
        first: MatchClause {
            root,
            extent: MatchExtent::Single,
            conditions: vec![
                MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Matches,
                    right: MatchValue::Bytes(WordText::from(file_regex.to_owned())),
                },
                MatchCondition {
                    left: MatchValue::Read(
                        Count(2),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("x".to_owned())),
                },
            ],
            or_groups: vec![],
            suppression,
        },
        alternatives: vec![],
    }
}

pub(in super::super) fn sparse_grammar_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 3, vec![1]),
            make_node(99, 1, 0, 3, vec![2]),
            make_node(3, 1, 1, 2, vec![]),
        ],
        tokens: vec![],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}
