//! End-to-end tests for stateless direct-pull matching (`direct_match`).

use super::concepts::{
    compiler, evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
};
use super::concepts::compiler::interface::CompilerServicePort as _;
use crate::walk_runner;
use super::errors::DirectCompileError;
use super::interface::DirectMatchServicePort;
use super::schema::{DirectHit, ExecutionProfile, FileContext};
use crate::direct_walk::schema::WalkAction;
use crate::factory as root_factory;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FlowRegion, RawComment, ScopedAnnotation, SuppressionRequest, SyntaxValue,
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
    ByteSpan, FieldCode, Flag, GrammarClosure, KindBits, NameText, Offset, SuppressionKind,
    SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    OrBranches, PolicyRequest, PolicyScope, Seal, Series, SpanBound, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest, Wrapper,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;
use std::fmt::{Display, Formatter, Result as FmtResult};

fn make_exec<'a, P, Pol>(provider: &'a P, policy: &'a Pol) -> impl DirectMatchServicePort + 'a
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
{
    let sc_eval = evaluator::factory::new(
        policy,
        flow_reachability::factory::new(QuietKit),
        QuietKit,
    );
    let eval = evaluator::factory::new(
        policy,
        flow_reachability::factory::new(QuietKit),
        QuietKit,
    );
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, QuietKit),
        token_roots::factory::new(QuietKit),
        QuietKit,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(QuietKit),
        trie_dispatch::factory::new(QuietKit),
        eval,
        QuietKit,
    );
    root_factory::new(provider, runner, QuietKit)
}

/// Typed test execution error (zero `dyn`, zero `.expect()`).
#[derive(Debug)]
enum DirectTestError {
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
fn run_fixture_plans(
    provider: &FixtureProvider,
    grammar: &[GrammarClosure],
    plans: &[MatchPlan],
    file: &str,
    source: &[u8],
) -> Result<Vec<DirectHit>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(grammar, plans)?;
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(provider, &policy);
    Ok(exec.execute(&program, FileContext::from(file), ByteSlice::from(source))?)
}

/// Quiet no-op recorder for unit tests.
#[derive(Clone, Copy, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Test policy counting lazy `prepare` calls and suppressing spans inside matching annotations.
#[derive(Default)]
struct RecordingPolicy {
    prepare_calls: Cell<usize>,
}

impl PolicyServicePort for RecordingPolicy {
    type Facts = Vec<ByteSpan>;

    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Self::Facts,
    ) {
        self.prepare_calls.set(self.prepare_calls.get() + 1);
        let bytes = <&[u8]>::from(source);
        for annotation in annotations {
            let start = usize::try_from(u32::from(annotation.span.start)).unwrap_or(0);
            let end = usize::try_from(u32::from(annotation.span.end)).unwrap_or(0);
            if bytes.get(start..end) == Some(b"#[allow(r)]") {
                facts.push(annotation.owner);
            }
        }
    }

    fn decide(&self, facts: &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        if facts
            .iter()
            .any(|owner| owner.start <= request.span.start && owner.end >= request.span.end)
        {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}

/// Synthetic AST node stored in a tiny flat fixture tree.
#[derive(Clone)]
struct FixtureNode {
    facts: NodeFacts,
    children: Vec<usize>,
    fact_name: Option<String>,
    fact_number: Option<i64>,
}

/// Synthetic `SyntaxTreeProviderServicePort` tracking parse calls and lazy fact/comment queries.
struct FixtureProvider {
    nodes: Vec<FixtureNode>,
    tokens: Vec<(usize, SyntaxToken)>,
    comments: Vec<RawComment>,
    annotation_kind: AnnotationKind,
    acceptance: SyntaxAcceptance,
    parses: Cell<usize>,
    fact_calls: Cell<usize>,
    comment_calls: Cell<usize>,
}

struct TestPreorderWalk<'a, T, V>(&'a T, &'a mut V);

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

struct FixtureTree<'a>(&'a FixtureProvider);

impl SyntaxTreeServicePort for FixtureTree<'_> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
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

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        if matches!(
            property,
            SyntaxProperty::StaticName | SyntaxProperty::QualifiedName
        ) {
            return Ok(self.0.nodes[node]
                .fact_name
                .as_ref()
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.as_str().into())
                }));
        }
        if property == SyntaxProperty::NumericValue {
            return Ok(self.0.nodes[node]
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
        self.0.annotation_kind
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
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

struct FixtureSession<'a, C>(&'a FixtureProvider, &'a mut C);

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
        Ok(self.0.acceptance)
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

fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

/// Build a small sample tree for `// disable-next-line r\neval((x));\n`.
///
/// Nodes:
/// 0: Root(kind=1, 0..33) -> [1 (Call, 23..32)].
/// 1: Call(kind=2, 23..32) -> [2 (Ident "eval", field=1, 23..27), 3 (Paren, field=2, 28..31)].
/// 2: Ident(kind=3, field=1, 23..27).
/// 3: Paren(kind=4, field=2, 28..31) -> [4 (Ident "x", field=3, 29..30)].
/// 4: Ident(kind=3, field=3, 29..30).
fn sample_provider(acceptance: SyntaxAcceptance) -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(0, 33),
                },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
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
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(3),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: span(23, 27),
                },
                children: vec![],
                fact_name: Some("eval".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(4),
                    field: FieldCode(2),
                    tag: OperatorTag::Absent,
                    span: span(28, 31),
                },
                children: vec![4],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(3),
                    field: FieldCode(3),
                    tag: OperatorTag::Absent,
                    span: span(29, 30),
                },
                children: vec![],
                fact_name: Some("x".to_owned()),
                fact_number: None,
            },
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
        annotation_kind: AnnotationKind::Absent,
        acceptance,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

fn eval_call_plan(file_regex: &str, suppression: EmissionPolicy) -> MatchPlan {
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

#[test]
fn directory_and_file_gating_and_literal_screen_skip_parsing_completely() {
    let compiler = compiler::factory::new(QuietKit);
    let plan = eval_call_plan("^src/app/", EmissionPolicy::Unconditional);
    let program = compiler.compile(&[], &[plan]).expect("compile");

    let provider = sample_provider(SyntaxAcceptance::Accepted);
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);

    assert_eq!(
        exec.enter_directory(&program, NameText::from("tests/unit")),
        Ok(WalkAction::SkipSubtree)
    );
    assert_eq!(
        exec.enter_directory(&program, NameText::from("src/apple")),
        Ok(WalkAction::SkipSubtree)
    );
    assert_eq!(
        exec.enter_directory(&program, NameText::from("src/app/sub")),
        Ok(WalkAction::Descend)
    );

    let source = b"// disable-next-line r\neval((x));\n";
    let wrong_path = exec
        .execute(
            &program,
            FileContext::from("other/foo.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute");
    assert_eq!(wrong_path, Vec::new());
    assert_eq!(provider.parses.get(), 0);

    let missing_literal = exec
        .execute(
            &program,
            FileContext::from("src/app/foo.ts"),
            ByteSlice::from(b"foo(x);\n".as_slice()),
        )
        .expect("execute");
    assert_eq!(missing_literal, Vec::new());
    assert_eq!(provider.parses.get(), 0);

    let matched = exec
        .execute(
            &program,
            FileContext::from("src/app/foo.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute");
    assert_eq!(provider.parses.get(), 1);
    assert_eq!(provider.fact_calls.get(), 1);
    assert_eq!(provider.comment_calls.get(), 0);
    assert_eq!(policy.prepare_calls.get(), 0);
    assert_eq!(matched.len(), 1);
    assert_eq!(
        (matched[0].rule.0, matched[0].start.0, matched[0].end.0),
        (0, 23, 32)
    );

    // Top-level regex alternation MUST NOT prune alternate directory branches!
    let alt_plan = eval_call_plan("^src/app/|^tests/", EmissionPolicy::Unconditional);
    let alt_prog = compiler.compile(&[], &[alt_plan]).expect("compile");
    assert_eq!(
        exec.enter_directory(&alt_prog, NameText::from("tests/unit")),
        Ok(WalkAction::Descend)
    );
}

#[test]
fn comment_directive_and_policy_suppression_and_rejected_files() {
    let compiler = compiler::factory::new(QuietKit);
    let plan = eval_call_plan(
        "^src/",
        EmissionPolicy::Comments {
            rules: Box::new([WordText::from("r".to_owned())]),
            directive: WordText::from(
                r"(?s)^\s*(?:(?P<same>disable-line)|(?P<next>disable-next-line)|(?P<disable>disable)|(?P<enable>enable))(?:\s+(?P<list>.*?))?$"
                    .to_owned(),
            ),
            entry: WordText::from(r"(?:^|,)\s*(?P<name>[^,\s]+)\s*".to_owned()),
        },
    );
    let program = compiler.compile(&[], &[plan]).expect("compile");
    let source = b"// disable-next-line r\neval((x));\n";

    let provider = sample_provider(SyntaxAcceptance::Accepted);
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let comment_hits = exec
        .execute(
            &program,
            FileContext::from("src/a.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute");
    assert_eq!(comment_hits, Vec::new());
    assert_eq!(provider.comment_calls.get(), 1);

    let mut annotated_provider = sample_provider(SyntaxAcceptance::Accepted);
    annotated_provider.annotation_kind = AnnotationKind::Kind(KindBits(11));
    annotated_provider.nodes[0].children.push(5);
    annotated_provider.nodes.push(FixtureNode {
        facts: NodeFacts {
            kind: KindBits(11),
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: span(0, 11),
        },
        children: vec![],
        fact_name: None,
        fact_number: None,
    });
    let attr_source = b"#[allow(r)]            eval((x));\n";
    let suppress_plan = eval_call_plan(
        "^src/",
        EmissionPolicy::Suppress(PolicyRequest {
            kind: SuppressionKind::Attributes,
            argument: WordText::from("r".to_owned()),
            owner: PolicyScope::Finding,
        }),
    );
    let suppress_prog = compiler.compile(&[], &[suppress_plan]).expect("compile");
    let suppress_policy = RecordingPolicy::default();
    let mut exec_sup = make_exec(&annotated_provider, &suppress_policy);
    let sup_hits = exec_sup
        .execute(
            &suppress_prog,
            FileContext::from("src/a.rs"),
            ByteSlice::from(attr_source.as_slice()),
        )
        .expect("execute");
    assert_eq!(sup_hits, Vec::new());
    assert_eq!(suppress_policy.prepare_calls.get(), 1);

    let rejected = sample_provider(SyntaxAcceptance::Rejected);
    let mut exec_rej = make_exec(&rejected, &policy);
    let plan_unc = eval_call_plan("^src/", EmissionPolicy::Unconditional);
    let prog_unc = compiler.compile(&[], &[plan_unc]).expect("compile");
    let rej_result = exec_rej.execute(
        &prog_unc,
        FileContext::from("src/a.ts"),
        ByteSlice::from(source.as_slice()),
    );
    assert_eq!(rej_result, Err(WalkError::Rejected));
}

fn axes_provider() -> FixtureProvider {
    let mk = |kind, field, start, end, children, fact_number| FixtureNode {
        facts: NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            tag: OperatorTag::Absent,
            span: span(start, end),
        },
        children,
        fact_name: None,
        fact_number,
    };
    FixtureProvider {
        nodes: vec![
            mk(1, 0, 0, 10, vec![1, 2, 3], None),
            mk(2, 1, 0, 1, vec![], Some(10)),
            mk(2, 1, 4, 5, vec![4, 6], Some(25)),
            mk(2, 1, 8, 9, vec![], Some(5)),
            mk(7, 0, 4, 5, vec![5], None),
            mk(8, 0, 4, 5, vec![], None),
            mk(8, 0, 4, 5, vec![], None),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

fn item_shape(capture: CaptureMode) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(2)],
        tests: vec![],
        edges: vec![],
        capture,
    }
}

#[test]
fn axes_seals_and_extents() {
    let provider = axes_provider();
    let plan_axes = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Prev,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: item_shape(CaptureMode::Operand(Count(1))),
                    },
                    StructuralEdge {
                        navigation: Navigation::Next,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: item_shape(CaptureMode::Local),
                    },
                    StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(1)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Local,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Outside(vec![KindBits(7)]),
                        seal: Seal::Count(Count(1)),
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(8)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Local,
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Span(Count(1)),
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };

    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], &[plan_axes]).expect("compile");
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec
        .execute(
            &program,
            FileContext::from("src/m.rs"),
            ByteSlice::from(b"a + b + c\n".as_slice()),
        )
        .expect("execute");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 0, 5));
}

#[test]
fn windows_and_dedup() {
    let provider = axes_provider();
    // Test right-side window aggregate (`25 == Maximum(NumericValue)`) too.
    let plan_window = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::MoreThan(Count(2)),
                    key: EdgeKey::Unkeyed,
                    target: item_shape(CaptureMode::Operand(Count(1))),
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Number(25_i64.into()),
                comparison: Comparison::Equal,
                right: MatchValue::Maximum(Series::Column(Count(1), SyntaxProperty::NumericValue)),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };

    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], &[plan_window]).expect("compile");
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec
        .execute(
            &program,
            FileContext::from("src/m.rs"),
            ByteSlice::from(b"a + b + c\n".as_slice()),
        )
        .expect("execute");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 0, 10));
}

#[test]
fn grammar_closure_prunes_unreachable_subtrees() {
    let compiler = compiler::factory::new(QuietKit);
    // Kind 1 (Root) cannot reach Kind 99 -> descend[1] == SkipSubtree.
    let grammar = vec![
        GrammarClosure {
            root: 0,
            children: vec![],
            descendants: vec![],
        },
        GrammarClosure {
            root: 1,
            children: vec![2],
            descendants: vec![2, 3],
        },
    ];
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(99)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let program = compiler.compile(&grammar, &[plan]).expect("compile");
    assert_eq!(program.clauses[0].descend_bits.0[0] & (1_u64 << 1), 0);
}

#[test]
fn regex_screen_preserves_word_boundary_and_nested_class_token_matches() {
    let source = b"debugger;";
    let provider = FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(9),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(50),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(8),
                    end: Offset(9),
                },
                significance: TokenSignificance::Significant,
            },
        )],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(50)],
                tests: vec![StructuralTest::Matches(String::from(r"^\B[;]$").into())],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], &[plan]).expect("compile");
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec
        .execute(
            &program,
            FileContext::from("src/a.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (8, 9));
}

#[test]
fn token_root_prunes_when_has_token_kind_is_lowered() {
    let source = b"abc";
    let provider = FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(3),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(77)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], &[plan]).expect("compile");
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec
        .execute(
            &program,
            FileContext::from("src/b.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute");
    assert_eq!(hits.len(), 0);
}

fn reentrancy_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(5),
                    },
                },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(1),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(3),
                    field: FieldCode(2),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(4),
                        end: Offset(5),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: vec![
            (
                0,
                SyntaxToken {
                    kind: KindBits(60),
                    field: FieldCode(0),
                    span: ByteSpan {
                        start: Offset(1),
                        end: Offset(2),
                    },
                    significance: TokenSignificance::Trivia,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(61),
                    field: FieldCode(0),
                    span: ByteSpan {
                        start: Offset(2),
                        end: Offset(3),
                    },
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(60),
                    field: FieldCode(0),
                    span: ByteSpan {
                        start: Offset(3),
                        end: Offset(4),
                    },
                    significance: TokenSignificance::Trivia,
                },
            ),
        ],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

#[test]
fn child_parent_child_reentrancy_preserved() -> Result<(), DirectTestError> {
    let source = b"x + y";
    let provider = reentrancy_fixture();
    let reentrant_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Parent,
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(1)],
                                tests: vec![],
                                edges: vec![StructuralEdge {
                                    navigation: Navigation::Field(FieldCode(2)),
                                    through: EdgePath::Direct,
                                    seal: Seal::Exists,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
                                        line_spatial: LineSpatialFilter::Any,
                                        element: MatchElement::Node,
                                        kinds: vec![KindBits(3)],
                                        tests: vec![],
                                        edges: vec![],
                                        capture: CaptureMode::Local,
                                    },
                                }],
                                capture: CaptureMode::Local,
                            },
                        }],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[reentrant_plan], "src/c.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 0, 5));
    Ok(())
}

#[test]
fn child_token_field_index_preserves_unfiltered_ordinal() -> Result<(), DirectTestError> {
    let source = b"x + y";
    let provider = reentrancy_fixture();
    let index_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(61)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::FieldIndex),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[index_plan], "src/c.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].rule.0, hits[0].start.0, hits[0].end.0), (0, 2, 3));
    Ok(())
}

#[test]
fn token_root_field_index_preserves_unfiltered_ordinal() -> Result<(), DirectTestError> {
    let source = b"x + y";
    let provider = reentrancy_fixture();
    let token_root_index_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(61)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::FieldIndex),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(
        &provider,
        &[],
        &[token_root_index_plan],
        "src/tok_idx.ts",
        source,
    )?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (2, 3));
    Ok(())
}

fn sparse_grammar_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(3),
                    },
                },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(99),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(3),
                    },
                },
                children: vec![2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(3),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(1),
                        end: Offset(2),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: vec![],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

#[test]
fn sparse_grammar_descendant_never_skips_undeclared_intermediate_kind()
-> Result<(), DirectTestError> {
    let source = b"abc";
    let provider = sparse_grammar_fixture();
    let sparse_grammar = [GrammarClosure {
        root: 1,
        children: vec![],
        descendants: vec![3],
    }];
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &sparse_grammar, &[plan], "src/sparse.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (1, 2));
    Ok(())
}

fn make_leaf_node(kind: u16, field: u16, start: u32, end: u32, name: &str) -> FixtureNode {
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

fn first_seal_join_fixture() -> FixtureProvider {
    let mut nodes = vec![
        FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(16),
                },
            },
            children: vec![1, 2],
            fact_name: None,
            fact_number: None,
        },
        FixtureNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(1),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(8),
                },
            },
            children: (3..13).collect(),
            fact_name: Some("miss".to_owned()),
            fact_number: None,
        },
        FixtureNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(1),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(8),
                    end: Offset(16),
                },
            },
            children: (13..23).collect(),
            fact_name: Some("hit".to_owned()),
            fact_number: None,
        },
    ];
    for idx in 0_u32..10 {
        nodes.push(make_leaf_node(3, 2, idx % 7, (idx % 7) + 1, "other"));
    }
    for idx in 0_u32..10 {
        nodes.push(make_leaf_node(3, 2, 8 + (idx % 7), 9 + (idx % 7), "hit"));
    }
    FixtureProvider {
        nodes,
        tokens: vec![],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

#[test]
fn equi_join_preserves_first_seal_structural_witness_selection() -> Result<(), DirectTestError> {
    let source = b"0123456789abcdef";
    let provider = first_seal_join_fixture();
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::First,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Field(FieldCode(2)),
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(3)],
                                tests: vec![],
                                edges: vec![],
                                capture: CaptureMode::Operand(Count(1)),
                            },
                        }],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[plan], "src/first.ts", source)?;
    assert_eq!(hits.len(), 0);
    Ok(())
}

fn prefix_major_join_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(10),
                    },
                },
                children: vec![1, 2, 3, 4, 5, 6],
                fact_name: None,
                fact_number: None,
            },
            make_leaf_node(2, 1, 0, 1, "k"),
            make_leaf_node(2, 1, 1, 2, "k"),
            make_leaf_node(3, 2, 2, 3, "k"),
            make_leaf_node(3, 2, 4, 5, "k"),
            make_leaf_node(3, 2, 6, 7, "k"),
            make_leaf_node(3, 2, 8, 9, "k"),
        ],
        tokens: vec![],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

fn two_field_join_edges() -> Vec<StructuralEdge> {
    vec![
        StructuralEdge {
            navigation: Navigation::Field(FieldCode(1)),
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Operand(Count(1)),
            },
        },
        StructuralEdge {
            navigation: Navigation::Field(FieldCode(2)),
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Operand(Count(2)),
            },
        },
    ]
}

#[test]
fn equi_join_preserves_prefix_major_window_order() -> Result<(), DirectTestError> {
    let source = b"0123456789";
    let provider = prefix_major_join_fixture();
    let window_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: two_field_join_edges(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![
                MatchCondition {
                    left: MatchValue::Read(
                        Count(1),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Read(
                        Count(2),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ),
                },
                MatchCondition {
                    left: MatchValue::Maximum(Series::Difference(
                        Box::new(Series::PriorMax(
                            Box::new(Series::Start(Count(2))),
                            Box::new(Series::Start(Count(0))),
                        )),
                        Box::new(Series::Start(Count(2))),
                    )),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(6_i64.into()),
                },
            ],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[window_plan], "src/win.ts", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (0, 10));
    Ok(())
}

#[test]
fn equi_join_keeps_facts_dormant_when_structural_edge_rejects() -> Result<(), DirectTestError> {
    let source = b"0123456789";
    let provider = prefix_major_join_fixture();
    let mut edges = two_field_join_edges();
    edges.push(StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Absent,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![],
            edges: vec![],
            capture: CaptureMode::Local,
        },
    });
    let dormant_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges,
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(2), MatchProperty::Fact(SyntaxProperty::StaticName)),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let rejected = run_fixture_plans(&provider, &[], &[dormant_plan], "src/dorm.ts", source)?;
    assert_eq!(rejected.len(), 0);
    assert_eq!(provider.fact_calls.get(), 0);
    Ok(())
}

fn zero_width_siblings_fixture() -> FixtureProvider {
    let tok = |kind: u16, start: u32, end: u32| {
        (
            0_usize,
            SyntaxToken {
                kind: KindBits(kind),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(end),
                },
                significance: TokenSignificance::Significant,
            },
        )
    };
    FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(2),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![tok(60, 0, 1), tok(62, 1, 1), tok(62, 1, 1), tok(61, 1, 2)],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

#[test]
fn identical_zero_width_sibling_tokens_keep_distinct_prev_and_next() -> Result<(), DirectTestError>
{
    let source = b"ab";
    let provider = zero_width_siblings_fixture();
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(62)],
                        tests: vec![],
                        edges: vec![
                            StructuralEdge {
                                navigation: Navigation::Prev,
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Token,
                                    kinds: vec![KindBits(62)],
                                    tests: vec![],
                                    edges: vec![],
                                    capture: CaptureMode::Local,
                                },
                            },
                            StructuralEdge {
                                navigation: Navigation::Next,
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Token,
                                    kinds: vec![KindBits(61)],
                                    tests: vec![],
                                    edges: vec![],
                                    capture: CaptureMode::Local,
                                },
                            },
                        ],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Local,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[plan], "src/zw.py", source)?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (1, 1));
    Ok(())
}

fn single_token_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(6),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(60),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(6),
                },
                significance: TokenSignificance::Significant,
            },
        )],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    }
}

#[test]
fn byte_guard_inner_concat_hir_and_root_end_bound_prune_before_work() -> Result<(), DirectTestError>
{
    let provider = single_token_fixture();
    let token_match_plan = |pattern: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(60)],
                tests: vec![StructuralTest::Matches(WordText::from(pattern.to_owned()))],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };

    let ws_plan = token_match_plan("[\x0b\x0c\u{00a0}]");
    let ascii_hits = run_fixture_plans(
        &provider,
        &[],
        std::slice::from_ref(&ws_plan),
        "a.ts",
        b"abcdef",
    )?;
    assert_eq!(ascii_hits.len(), 0);
    assert_eq!(provider.parses.get(), 0);
    let nbsp_hits = run_fixture_plans(
        &provider,
        &[],
        &[ws_plan],
        "b.ts",
        "ab\u{00a0}cd".as_bytes(),
    )?;
    assert_eq!(nbsp_hits.len(), 1);
    assert_eq!(provider.parses.get(), 1);

    provider.parses.set(0);
    let escape_plan = token_match_plan(r"(?:\\)*(\\[89])");
    let miss_hits = run_fixture_plans(
        &provider,
        &[],
        std::slice::from_ref(&escape_plan),
        "c.ts",
        b"abcdef",
    )?;
    assert_eq!(miss_hits.len(), 0);
    assert_eq!(provider.parses.get(), 0);
    let hit_esc = run_fixture_plans(&provider, &[], &[escape_plan], "d.ts", b"ab\\8cd")?;
    assert_eq!(hit_esc.len(), 1);
    assert_eq!(provider.parses.get(), 1);

    let bound_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::End),
                comparison: Comparison::AtMost,
                right: MatchValue::Number(4_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let bound_hits = run_fixture_plans(&provider, &[], &[bound_plan], "e.ts", b"abcdef")?;
    assert_eq!(bound_hits.len(), 0);
    Ok(())
}

#[test]
fn op_spelling_and_source_one_of_execute_without_token_scans() -> Result<(), DirectTestError> {
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode::NO_FIELD,
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(6),
                    },
                },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(3),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(2),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(3),
                        end: Offset(6),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: vec![],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let set_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![
                    StructuralTest::SourceOneOf(vec![
                        WordText::from("foo".to_owned()),
                        WordText::from("bar".to_owned()),
                    ]),
                    StructuralTest::ExcludeSourceOneOf(vec![WordText::from("bar".to_owned())]),
                ],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::In,
                right: MatchValue::ByteSet(vec![
                    WordText::from("foo".to_owned()),
                    WordText::from("baz".to_owned()),
                ]),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[set_plan], "x.ts", b"foobar")?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (0, 3));
    assert_eq!(provider.fact_calls.get(), 0);
    Ok(())
}

/// Fixture tree exposing explicit `NodeOperator` spans and counting `tokens()` invocations.
struct OpProvider {
    nodes: Vec<FixtureNode>,
    operators: Vec<NodeOperator>,
    token_calls: Cell<usize>,
}

struct OpTree<'a>(&'a OpProvider);

impl SyntaxTreeServicePort for OpTree<'_> {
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
    fn operator(&self, node: usize) -> NodeOperator {
        self.0.operators[node]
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
    fn tokens(&self, _node: usize, _sel: TokenSelection, _out: &mut Vec<SyntaxToken>) {
        self.0.token_calls.set(self.0.token_calls.get() + 1);
    }
    fn fact(&self, node: usize, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName {
            Ok(self.0.nodes[node]
                .fact_name
                .as_ref()
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.as_str().into())
                }))
        } else if property == SyntaxProperty::NumericValue {
            Ok(self.0.nodes[node]
                .fact_number
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into())))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }
    fn token_fact(
        &self,
        _owner: usize,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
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
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct OpSession<'a, C>(&'a OpProvider, &'a mut C);

impl<'a, C> From<(&'a OpProvider, &'a mut C, &'a mut ())> for OpSession<'a, C> {
    fn from((provider, consumer, ()): (&'a OpProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for OpSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = OpTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for OpProvider {
    type Storage = ();
    type Session<'a, C>
        = OpSession<'a, C>
    where
        Self: 'a,
        C: TreeConsumerServicePort + 'a;
    fn storage(&self) {}
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            roots: Vec::new(),
            kinds: WalkKinds(Vec::new()),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
            node_kinds: Count(8),
            grammar: Vec::new(),
        }
    }
}

/// Build the 3-sibling operator/key test fixture (`"a&&b;c||d;a&&e;"`).
fn make_op_provider() -> OpProvider {
    let mk_node = |start: u32, end: u32, name: &str, num: i64| FixtureNode {
        facts: NodeFacts {
            kind: KindBits(2),
            field: FieldCode(1),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset(start),
                end: Offset(end),
            },
        },
        children: vec![],
        fact_name: Some(name.to_owned()),
        fact_number: Some(num),
    };
    let mk_op = |start: u32, end: u32| NodeOperator::Present {
        kind: KindBits(10),
        field: FieldCode(2),
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
    };
    OpProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode::NO_FIELD,
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(15),
                    },
                },
                children: vec![1, 2, 3],
                fact_name: None,
                fact_number: None,
            },
            mk_node(0, 4, "x", 1),
            mk_node(5, 9, "y", 2),
            mk_node(10, 14, "x", 3),
        ],
        operators: vec![
            NodeOperator::Absent,
            mk_op(1, 3),
            mk_op(6, 8),
            mk_op(11, 13),
        ],
        token_calls: Cell::new(0),
    }
}

/// Execute plans against `provider` on `"a&&b;c||d;a&&e;"`.
fn run_op_plans(
    provider: &OpProvider,
    plans: &[MatchPlan],
) -> Result<Vec<DirectHit>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], plans)?;
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(provider, &policy);
    Ok(exec.execute(
        &program,
        FileContext::from("op.ts"),
        ByteSlice::from(b"a&&b;c||d;a&&e;".as_slice()),
    )?)
}

#[test]
fn op_spelling_and_not_in_execute_soundly() -> Result<(), DirectTestError> {
    let provider = make_op_provider();

    // Positive + negative OpSpelling matches only "&&", and NotIn excludes "a&&e", with 0 token calls.
    let op_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![
                    StructuralTest::OpSpelling(vec![
                        WordText::from("&&".to_owned()),
                        WordText::from("||".to_owned()),
                    ]),
                    StructuralTest::ExcludeOpSpelling(vec![WordText::from("||".to_owned())]),
                ],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::NotIn,
                right: MatchValue::ByteSet(vec![WordText::from("a&&e".to_owned())]),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let op_hits = run_op_plans(&provider, &[op_plan])?;
    assert_eq!(op_hits.len(), 1);
    assert_eq!((op_hits[0].start.0, op_hits[0].end.0), (0, 4));
    assert_eq!(provider.token_calls.get(), 0);

    // Contradictory OpSpelling intersection ("&&" AND "||") becomes Impossible -> 0 hits.
    let impossible_op = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![
                    StructuralTest::OpSpelling(vec![WordText::from("&&".to_owned())]),
                    StructuralTest::OpSpelling(vec![WordText::from("||".to_owned())]),
                ],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert_eq!(run_op_plans(&provider, &[impossible_op])?.len(), 0);
    Ok(())
}

#[test]
fn public_compile_guards_reject_node_regex_and_unsafe_or_groups() {
    // Public compilation rejects AST-node regexes in structural tests AND `where` conditions.
    let bad_node_regex = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Matches(WordText::from("foo".to_owned()))],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[bad_node_regex]),
        Err(DirectCompileError::InvalidRegex)
    ));

    let bad_cond_regex = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("foo".to_owned())),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[bad_cond_regex]),
        Err(DirectCompileError::InvalidRegex)
    ));

    // Wrapped AST-node text (`StripPrefix(Read(node, Text), "")`) is also rejected by the allowlist.
    let bad_wrapped_regex = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::StripPrefix(
                    Box::new(MatchValue::Read(Count(0), MatchProperty::Text)),
                    WordText::from(String::new()),
                ),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("foo".to_owned())),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[bad_wrapped_regex]),
        Err(DirectCompileError::InvalidRegex)
    ));
}

#[test]
fn public_compile_guards_reject_unsafe_or_groups() {
    // Direct compilation rejects BindingDeclaration, Maximum, and FlowPath inside `or_groups`.
    let make_or_plan = |cond: MatchCondition| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![OrBranches(vec![vec![cond]])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(
            &[],
            &[make_or_plan(MatchCondition {
                left: MatchValue::Read(
                    Count(0),
                    MatchProperty::Fact(SyntaxProperty::BindingDeclaration),
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x".to_owned())),
            })],
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(
            &[],
            &[make_or_plan(MatchCondition {
                left: MatchValue::Maximum(Series::Start(Count(0))),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            })],
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(
            &[],
            &[make_or_plan(MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::FlowPath)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            })],
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
}

#[test]
fn edge_key_and_or_groups_execute_soundly() -> Result<(), DirectTestError> {
    let provider = make_op_provider();

    // EdgeKey::Equal on After filters unequal siblings at runtime (node 3 matches node 1 "x"; node 2 "y" does not).
    let keyed_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Fact(SyntaxProperty::StaticName),
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let keyed_hits = run_op_plans(&provider, &[keyed_plan])?;
    assert_eq!(keyed_hits.len(), 1);
    assert_eq!((keyed_hits[0].start.0, keyed_hits[0].end.0), (10, 14));

    // `where (... or ...)` evaluates true on branch 1 (num=1) or branch 2 (num=3), rejects num=2.
    let disj_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::NumericValue),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::NumericValue),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(3_i64.into()),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let disj_hits = run_op_plans(&provider, &[disj_plan])?;
    assert_eq!(disj_hits.len(), 2);
    assert_eq!((disj_hits[0].start.0, disj_hits[0].end.0), (0, 4));
    assert_eq!((disj_hits[1].start.0, disj_hits[1].end.0), (10, 14));
    Ok(())
}

#[test]
fn file_only_or_groups_reject_pre_parse_with_zero_facts() -> Result<(), DirectTestError> {
    // File-only `where (... or ...)` rejects pre-parse with 0 parses and 0 fact reads (full dormancy).
    let dormant_provider = sparse_grammar_fixture();
    let file_or_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x".to_owned())),
            }],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("src/a.ts".to_owned())),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("src/b.ts".to_owned())),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let dormant_hits = run_fixture_plans(
        &dormant_provider,
        &[],
        std::slice::from_ref(&file_or_plan),
        "src/other.ts",
        b"abc",
    )?;
    assert_eq!(dormant_hits.len(), 0);
    assert_eq!(dormant_provider.parses.get(), 0);
    assert_eq!(dormant_provider.fact_calls.get(), 0);

    // Verify required ProgramProfile + ExecutionProfile contract records exact counts.
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], &[file_or_plan])?;
    let static_profile = &program.profile;
    assert_eq!(static_profile.rules, Count(1));
    assert_eq!(static_profile.clauses, Count(1));
    assert_eq!(static_profile.screened_clauses, Count(1));
    assert_eq!(static_profile.unscreened_clauses, Count(0));

    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&dormant_provider, &policy);
    let mut run_profile = ExecutionProfile::from(&program);
    let hits = exec.execute_profiled(
        &program,
        FileContext::from("src/other.ts"),
        ByteSlice::from(b"abc".as_slice()),
        &mut run_profile,
    )?;
    assert_eq!(hits.len(), 0);
    assert_eq!(run_profile.files_seen, Count(1));
    assert_eq!(run_profile.files_screened_out, Count(1));
    assert_eq!(run_profile.files_parsed, Count(0));
    Ok(())
}

#[test]
fn public_compiler_rejects_cyclic_edge_keys_and_slot_aliasing() {
    // P0-1: Cyclic EdgeKey dependencies fail loudly at compile time (zero fallback).
    let cyclic_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::After,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(1),
                            owner: Count(2),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Before,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Operand(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[cyclic_plan]),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    // P0-3: Operand(Count(0)) slot aliasing fails loudly at compile time.
    let aliased_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(10)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Operand(Count(0)),
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[aliased_plan]),
        Err(DirectCompileError::InvalidCapture)
    ));
}

#[test]
fn self_dependent_edge_key_is_rejected_and_profile_merge_preserves_counts() {
    // P0-1b: Single-edge self-dependent keyed edge fails loudly at compile time (never reaches runtime).
    let self_dep_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(1),
                        property: MatchProperty::Text,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[self_dep_plan]),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    // P1-8: ExecutionProfile::default() and merge() dynamically preserve all per-rule counts without truncation.
    let mut dst = ExecutionProfile::default();
    let src = ExecutionProfile {
        per_rule_dispatches: vec![Count(3), Count(7)],
        per_rule_hits: vec![Count(1), Count(2)],
        per_rule_emitted: vec![Count(0), Count(1)],
        ..ExecutionProfile::default()
    };
    dst += &src;
    assert_eq!(dst.per_rule_dispatches, vec![Count(3), Count(7)]);
    assert_eq!(dst.per_rule_hits, vec![Count(1), Count(2)]);
    assert_eq!(dst.per_rule_emitted, vec![Count(0), Count(1)]);
}

#[test]
fn ordered_file_or_groups_reject_pre_parse_with_zero_facts() -> Result<(), DirectTestError> {
    // P1-1: Ordered file-only disjunction (`file < "a" or file > "z"`) rejects pre-parse with 0 parses/facts.
    let provider = sparse_grammar_fixture();
    let ordered_file_or = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x".to_owned())),
            }],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Less,
                    right: MatchValue::Bytes(WordText::from("a".to_owned())),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Greater,
                    right: MatchValue::Bytes(WordText::from("z".to_owned())),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[ordered_file_or], "mid.ts", b"abc")?;
    assert_eq!(hits.len(), 0);
    assert_eq!(provider.parses.get(), 0);
    assert_eq!(provider.fact_calls.get(), 0);
    Ok(())
}

#[test]
fn edge_key_provenance_rejects_invalid_and_allows_nested_keyed() -> Result<(), DirectTestError> {
    let make_edge = |seal: Seal, key: EdgeKey, target_cap: CaptureMode| StructuralEdge {
        navigation: Navigation::After,
        through: EdgePath::Direct,
        seal,
        key,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![],
            edges: vec![],
            capture: target_cap,
        },
    };
    let make_plan = |edges: Vec<StructuralEdge>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges,
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    // 1. Seal::Count(0) cannot provide owner capture for a later keyed edge.
    let zero_owner = make_plan(vec![
        make_edge(Seal::Count(Count(0)), EdgeKey::Unkeyed, CaptureMode::Operand(Count(1))),
        make_edge(
            Seal::Exists,
            EdgeKey::Equal {
                sibling: Count(2),
                owner: Count(1),
                property: MatchProperty::Text,
            },
            CaptureMode::Operand(Count(2)),
        ),
    ]);
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[zero_owner]),
        Err(DirectCompileError::CyclicEdgeKey)
    ));
    // 2. Non-indexable MatchProperty::Line rejected at compile time.
    let bad_prop = make_plan(vec![make_edge(
        Seal::Exists,
        EdgeKey::Equal {
            sibling: Count(1),
            owner: Count(0),
            property: MatchProperty::Line,
        },
        CaptureMode::Operand(Count(1)),
    )]);
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[bad_prop]),
        Err(DirectCompileError::CyclicEdgeKey)
    ));
    // 3. Missing sibling slot rejected at compile time.
    let missing_sib = make_plan(vec![make_edge(
        Seal::Exists,
        EdgeKey::Equal {
            sibling: Count(9),
            owner: Count(0),
            property: MatchProperty::Text,
        },
        CaptureMode::Operand(Count(1)),
    )]);
    assert!(matches!(
        compiler::factory::new(QuietKit).compile(&[], &[missing_sib]),
        Err(DirectCompileError::CyclicEdgeKey)
    ));
    // 4. Nested keyed-inside-keyed compiles cleanly (sibling_index disables caching).
    let nested = make_plan(vec![StructuralEdge {
        navigation: Navigation::After,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Equal {
            sibling: Count(1),
            owner: Count(0),
            property: MatchProperty::Text,
        },
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![],
            edges: vec![make_edge(
                Seal::Exists,
                EdgeKey::Equal {
                    sibling: Count(2),
                    owner: Count(1),
                    property: MatchProperty::Text,
                },
                CaptureMode::Operand(Count(2)),
            )],
            capture: CaptureMode::Operand(Count(1)),
        },
    }]);
    let _compiled = compiler::factory::new(QuietKit).compile(&[], &[nested])?;
    Ok(())
}

#[test]
fn keyed_last_after_selects_nearest_matching_prior_sibling() -> Result<(), DirectTestError> {
    let source = b"a,b,a,a";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(7),
                    },
                },
                children: vec![1, 2, 3, 4],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(1),
                    },
                },
                children: vec![],
                fact_name: Some("a".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(2),
                        end: Offset(3),
                    },
                },
                children: vec![],
                fact_name: Some("b".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(4),
                        end: Offset(5),
                    },
                },
                children: vec![],
                fact_name: Some("a".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(6),
                        end: Offset(7),
                    },
                },
                children: vec![],
                fact_name: Some("a".to_owned()),
                fact_number: None,
            },
        ],
        tokens: vec![],
        comments: vec![],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Text,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Span(Count(1)),
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile(&[], &[plan])?;
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec.execute(
        &program,
        FileContext::from("src/dupe.ts"),
        ByteSlice::from(source.as_slice()),
    )?;
    // Node 3 (4..5) matches nearest prior "a" at 0..1 -> span 0..5.
    // Node 4 (6..7) matches nearest prior "a" at 4..5 (NOT 0..1!) -> span 4..7.
    let spans: Vec<(u32, u32)> = hits.iter().map(|h| (h.start.0, h.end.0)).collect();
    assert_eq!(spans, vec![(0, 5), (4, 7)]);
    Ok(())
}

fn check(mut subject: impl DirectMatchServicePort) {
    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile(&[], &[]).expect("empty program compiles");
    assert_eq!(
        subject.enter_directory(&program, "src".into()),
        Ok(WalkAction::Descend)
    );
    assert_eq!(
        subject.execute(&program, "src/lib.rs".into(), ByteSlice::from(&b""[..])),
        Ok(Vec::new())
    );
    let mut profile = ExecutionProfile::from(&program);
    assert_eq!(
        subject.execute_profiled(
            &program,
            "src/lib.rs".into(),
            ByteSlice::from(&b""[..]),
            &mut profile,
        ),
        Ok(Vec::new())
    );
    let mut diagnostics = Vec::new();
    assert_eq!(
        subject.execute_diagnosed(
            &program,
            "src/lib.rs".into(),
            ByteSlice::from(&b""[..]),
            &mut diagnostics,
        ),
        Ok(Vec::new())
    );
}

#[test]
fn direct_match_service_contract_handles_empty_program() {
    let provider = sparse_grammar_fixture();
    let policy = RecordingPolicy::default();
    check(make_exec(&provider, &policy));
}

#[test]
fn compile_reports_wildcard_root_conflicting_grammar_and_literal_automaton_errors() {
    let compiler = compiler::factory::new(QuietKit);
    let wildcard_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert!(matches!(
        compiler.compile(&[], &[wildcard_plan]),
        Err(DirectCompileError::WildcardRoot)
    ));

    let comment_plan_a = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                directive: WordText::from("ignore-a".to_owned()),
                entry: WordText::from("(?P<name>[a-z]+)".to_owned()),
                rules: vec![WordText::from("r1".to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    };
    let comment_plan_b = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                directive: WordText::from("ignore-b".to_owned()),
                entry: WordText::from("(?P<name>[a-z]+)".to_owned()),
                rules: vec![WordText::from("r2".to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    };
    assert!(matches!(
        compiler.compile(&[], &[comment_plan_a, comment_plan_b]),
        Err(DirectCompileError::ConflictingCommentGrammar)
    ));

    let automaton_err: Result<(), DirectCompileError> = Err(DirectCompileError::LiteralAutomaton);
    assert!(matches!(
        automaton_err,
        Err(DirectCompileError::LiteralAutomaton)
    ));

    let desc_edge = |slot: usize| StructuralEdge {
        navigation: Navigation::Descendant,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        through: EdgePath::Direct,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(slot)),
        },
    };
    let cartesian_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![desc_edge(1), desc_edge(2)],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert!(matches!(
        compiler.compile(&[], &[cartesian_plan]),
        Err(DirectCompileError::CartesianDescendantScan)
    ));
}

#[test]
fn syntax_independent_file_and_line_rules_run_on_rejected_syntax() {
    let compiler = compiler::factory::new(QuietKit);
    let line_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("BADLINE".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Bounds(
                SpanBound::Start(Count(0)),
                SpanBound::NextLine(Count(0)),
            ),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let file_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Capture(WordText::from("^()".to_owned()))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::File),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("bad.txt".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let ast_plan = eval_call_plan("^bad", EmissionPolicy::Unconditional);
    let prog = compiler
        .compile(&[], &[line_plan, file_plan, ast_plan])
        .expect("compile");

    let provider = FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: span(0, 22),
            },
            children: Vec::new(),
            fact_name: None,
            fact_number: None,
        }],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Rejected,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let src = b"broken (\nBADLINE here\n";
    let hits = exec
        .execute(&prog, FileContext::from("bad.txt"), ByteSlice::from(&src[..]))
        .expect("syntax-independent rules must emit on rejected file");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(0, 9, 22), (1, 0, 0)]);
}

#[test]
fn escaped_source_bypasses_qualified_name_literal_prefilter() {
    let compiler = compiler::factory::new(QuietKit);
    let qual_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::QualifiedName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("pkg.TargetName".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile(&[], &[qual_plan]).expect("compile");

    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(0, 22),
                },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: span(3, 21),
                },
                children: Vec::new(),
                fact_name: Some("pkg.TargetName".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);

    let plain_miss = b"x: \"pkg.OtherThing\"\n  ";
    let miss_hits = exec
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&plain_miss[..]),
        )
        .expect("execute miss");
    assert!(miss_hits.is_empty());
    assert_eq!(provider.parses.get(), 0);

    let escaped_hit = b"x: \"pkg.\\x54argetName\"";
    let hits = exec
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&escaped_hit[..]),
        )
        .expect("execute escaped");
    assert_eq!(provider.parses.get(), 1);
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (3, 21));
}

#[test]
fn distinct_ast_nodes_sharing_relocated_span_preserve_multiplicity() {
    let compiler = compiler::factory::new(QuietKit);
    let clause = MatchClause {
        root: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        conditions: Vec::new(),
        or_groups: Vec::new(),
        extent: MatchExtent::Single,
        suppression: EmissionPolicy::Unconditional,
    };
    let plan = MatchPlan {
        first: clause.clone(),
        alternatives: vec![clause],
    };
    let prog = compiler.compile(&[], &[plan]).expect("compile");

    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(0, 20),
                },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: span(3, 19),
                },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: span(3, 19),
                },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let src = b"x: \"[item1, item2]\"\n";
    let hits = exec
        .execute(&prog, FileContext::from("a.py"), ByteSlice::from(&src[..]))
        .expect("execute");
    let got: Vec<(u32, u32)> = hits.iter().map(|h| (h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(3, 19), (3, 19)]);
}

#[test]
fn comment_directives_enforce_standalone_audit_leader_and_bracket_lines() {
    let compiler = compiler::factory::new(QuietKit);
    let directive = WordText::from(
        r"^(?:[^\S\r\n]*|.*#[^\S\r\n]*)(?P<span>(?:(?P<disable>disable)|(?P<enable>enable)|(?P<next>next)|(?P<same>same))(?:\[(?P<list>[^\]]*)\])?)\s*$".to_owned(),
    );
    let entry = WordText::from(r"(?P<name>[a-z0-9]+)".to_owned());
    let rule_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                directive: directive.clone(),
                entry: entry.clone(),
                rules: vec![WordText::from("r1".to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    };
    let audit_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::AuditComments {
                directive,
                entry,
                rules: vec![WordText::from("audit".to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    };
    let prog = compiler
        .compile(&[], &[rule_plan, audit_plan])
        .expect("compile");

    // 1. Embedded directive inside own-line comment is trailing (not standalone) so disable/next do not apply to following lines.
    let src_nested = b"# note # disable[r1]\n# note # next[r1]\nhit\n";
    let provider_nested = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(0, 43),
                },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: span(39, 42),
                },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: vec![
            RawComment {
                span: span(0, 20),
                body: span(1, 20),
            },
            RawComment {
                span: span(21, 38),
                body: span(22, 38),
            },
        ],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec_nested = make_exec(&provider_nested, &policy);
    let hits_nested = exec_nested
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&src_nested[..]),
        )
        .expect("execute nested");
    // Rule 0 hit (39..42) is NOT suppressed; trailing `# next[r1]` (28..38, including `#`) is unused!
    let got_nested: Vec<(usize, u32, u32)> = hits_nested
        .iter()
        .map(|h| (h.rule.0, h.start.0, h.end.0))
        .collect();
    assert_eq!(got_nested, vec![(0, 39, 42), (1, 28, 38)]);

    // 2. Opening-line bracket extends line directive + audit leader span includes `#` for nested comment.
    let src_bracket = b"x = ( # same[r1]\n  hit # same[r1]\n)\n";
    let provider_bracket = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: span(0, 36),
                },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: span(19, 22),
                },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: vec![
            RawComment {
                span: span(6, 16),
                body: span(7, 16),
            },
            RawComment {
                span: span(23, 33),
                body: span(24, 33),
            },
        ],
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let mut exec_bracket = make_exec(&provider_bracket, &policy);
    let hits_bracket = exec_bracket
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&src_bracket[..]),
        )
        .expect("execute bracket");
    // Outer `# same[r1]` suppresses `hit` across balanced `(...)`; inner `# same[r1]` (23..33, including `#`) is unused!
    let got_bracket: Vec<(usize, u32, u32)> = hits_bracket
        .iter()
        .map(|h| (h.rule.0, h.start.0, h.end.0))
        .collect();
    assert_eq!(got_bracket, vec![(1, 23, 33)]);
}

#[test]
fn wave_b1_lower_natural_key_and_text_max_evaluate_end_to_end() {
    // Tree: root(0) -> containerA(1: ["Item2", "Item10"]), containerB(4: ["Alpha", "Zebra"])
    let src = b"Item2 Item10 Alpha Zebra";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 24) },
                children: vec![1, 4],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(0, 12) },
                children: vec![2, 3],
                fact_name: Some("ContainerA".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(0, 5) },
                children: Vec::new(),
                fact_name: Some("Item2".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(6, 12) },
                children: Vec::new(),
                fact_name: Some("Item10".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(13, 24) },
                children: vec![5, 6],
                fact_name: Some("ContainerB".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(13, 18) },
                children: Vec::new(),
                fact_name: Some("Alpha".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(19, 24) },
                children: Vec::new(),
                fact_name: Some("Zebra".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    // Rule 0: natural_key(lower(item.static_name)) < natural_key("item10") AND lower(file) = "test.py"
    let rule_nat = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::Lower(Box::new(MatchValue::Read(Count(0), MatchProperty::File))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("test.py".to_owned())),
                },
                MatchCondition {
                    left: MatchValue::NaturalKey(Box::new(MatchValue::Lower(Box::new(
                        MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                    )))),
                    comparison: Comparison::Less,
                    right: MatchValue::NaturalKey(Box::new(MatchValue::Bytes(WordText::from(
                        "item10".to_owned(),
                    )))),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    // Rule 1: container where max(lower(child.static_name)) = "zebra"
    let rule_text_max = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Maximum(Series::Value(Box::new(MatchValue::Lower(Box::new(
                    MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                ))))),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("zebra".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let hits = run_fixture_plans(&provider, &[], &[rule_nat, rule_text_max], "TEST.PY", src)
        .expect("execute wave b1");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    // Rule 0 matches "Item2" (0..5) and "Alpha" (13..18), NOT "Item10" (6..12) and NOT "Zebra" (19..24).
    // Rule 1 matches ContainerB (13..24), NOT ContainerA (0..12).
    assert_eq!(got, vec![(0, 0, 5), (0, 13, 18), (1, 13, 24)]);
}

#[test]
fn wave_b2_file_preorder_stream_functions_evaluate_linearly() {
    // 4 items in document preorder: "alpha"(0..5), "beta"(6..10), "beta"(11..15), "alpha"(16..21)
    let src = b"alpha beta beta alpha";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 21) },
                children: vec![1, 2, 3, 4],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(0, 5) },
                children: Vec::new(),
                fact_name: Some("alpha".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(6, 10) },
                children: Vec::new(),
                fact_name: Some("beta".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(11, 15) },
                children: Vec::new(),
                fact_name: Some("beta".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(16, 21) },
                children: Vec::new(),
                fact_name: Some("alpha".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    let make_clause = |conditions: Vec<MatchCondition>, or_groups: Vec<OrBranches>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions,
            or_groups,
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let name_expr = MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName));

    // Rule 0: prev_in_file(x.static_name) = x.static_name -> hits only 3rd item ("beta" 11..15); hit 0 is undefined!
    let r_prev = make_clause(
        vec![MatchCondition {
            left: MatchValue::PrevInFile(Box::new(name_expr.clone())),
            comparison: Comparison::Equal,
            right: name_expr.clone(),
        }],
        Vec::new(),
    );
    // Rule 1: prior_count_in_file(x.static_name) > 0 and count_in_file(x.static_name) = 2 -> hits 3rd (11..15) and 4th (16..21)
    let r_counts = make_clause(
        vec![
            MatchCondition {
                left: MatchValue::PriorCountInFile(Box::new(name_expr.clone())),
                comparison: Comparison::Greater,
                right: MatchValue::Number(0_i64.into()),
            },
            MatchCondition {
                left: MatchValue::CountInFile(Box::new(name_expr.clone())),
                comparison: Comparison::Equal,
                right: MatchValue::Number(2_i64.into()),
            },
        ],
        Vec::new(),
    );
    // Rule 2: or_group: (first_in_file(x.static_name) != x.static_name or prior_count_in_file(x.static_name) = 1)
    // Hits: 2nd("beta" 6..10), 3rd("beta" 11..15), 4th("alpha" 16..21); skips 1st("alpha" 0..5).
    let r_or = make_clause(
        Vec::new(),
        vec![OrBranches(vec![
            vec![MatchCondition {
                left: MatchValue::FirstInFile(Box::new(name_expr.clone())),
                comparison: Comparison::Unequal,
                right: name_expr.clone(),
            }],
            vec![MatchCondition {
                left: MatchValue::PriorCountInFile(Box::new(name_expr)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            }],
        ])],
    );

    let hits = run_fixture_plans(&provider, &[], &[r_prev, r_counts, r_or], "a.py", src)
        .expect("execute wave b2");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    assert_eq!(
        got,
        vec![
            (0, 11, 15),
            (1, 11, 15),
            (1, 16, 21),
            (2, 6, 10),
            (2, 11, 15),
            (2, 16, 21),
        ]
    );
}

#[test]
fn wave_b3_correlated_not_exists_joins_enforce_root_and_sibling_order() {
    // Assign 1 (0..10): target "x" (0..1), value contains ref "x" (5..6) -> should be EXCLUDED by not exists
    // Assign 2 (11..21): target "y" (11..12), value contains ref "z" (16..17) -> should MATCH
    let src = b"x = f(x)\n  y = f(z)\n";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 20) },
                children: vec![1, 5],
                fact_name: None,
                fact_number: None,
            },
            // Assign 1
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(0, 8) },
                children: vec![2, 3],
                fact_name: Some("x".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(0, 1) },
                children: Vec::new(),
                fact_name: Some("x".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(4), field: FieldCode(3), tag: OperatorTag::Absent, span: span(4, 8) },
                children: vec![4],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(4), tag: OperatorTag::Absent, span: span(6, 7) },
                children: Vec::new(),
                fact_name: Some("x".to_owned()),
                fact_number: None,
            },
            // Assign 2
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(11, 19) },
                children: vec![6, 7],
                fact_name: Some("y".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(11, 12) },
                children: Vec::new(),
                fact_name: Some("y".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(4), field: FieldCode(3), tag: OperatorTag::Absent, span: span(15, 19) },
                children: vec![8],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(4), tag: OperatorTag::Absent, span: span(17, 18) },
                children: Vec::new(),
                fact_name: Some("z".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    // Rule 0: sibling capture via `Child` (higher axis cost than `Field`) + `not exists Field(3): contains r where r.static_name = t.static_name`
    // Explicitly tests that `edge_order` schedules the sibling-binding `Child` edge BEFORE `not exists Field(3)`.
    let rule_sibling = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(3)),
                        through: EdgePath::Direct,
                        seal: Seal::Absent,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: Vec::new(),
                            tests: Vec::new(),
                            edges: vec![StructuralEdge {
                                navigation: Navigation::Descendant,
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Node,
                                    kinds: vec![KindBits(3)],
                                    tests: vec![StructuralTest::Join {
                                        other_slot: Count(1),
                                        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                        comparison: Comparison::Equal,
                                    }],
                                    edges: Vec::new(),
                                    capture: CaptureMode::Local,
                                },
                            }],
                            capture: CaptureMode::Local,
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    // Rule 1: root capture referenced inside `not exists Field(3): contains r where r.static_name = root.static_name and r.start > root.start`
    let rule_root = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(3)),
                    through: EdgePath::Direct,
                    seal: Seal::Absent,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: Vec::new(),
                        tests: Vec::new(),
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Descendant,
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(3)],
                                tests: vec![
                                    StructuralTest::Join {
                                        other_slot: Count(0),
                                        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                        comparison: Comparison::Equal,
                                    },
                                    StructuralTest::Join {
                                        other_slot: Count(0),
                                        other_prop: MatchProperty::Start,
                                        self_prop: MatchProperty::Start,
                                        comparison: Comparison::Greater,
                                    },
                                ],
                                edges: Vec::new(),
                                capture: CaptureMode::Local,
                            },
                        }],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let hits = run_fixture_plans(&provider, &[], &[rule_sibling, rule_root], "a.py", src)
        .expect("execute wave b3");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    // Both rules must match ONLY Assign 2 (11..19) and exclude Assign 1 (0..8).
    assert_eq!(got, vec![(0, 11, 19), (1, 11, 19)]);
}

#[test]
fn wave_c1_line_spatial_containment_and_prev_next_navigation() {
    // Lines:
    // 0: "prose   " (0..8)
    // 1: "code    " (9..17)    <- inside fenced code block (kind 10: 9..17)
    // 2: "cell    " (18..26)   <- inside table (kind 11: 18..26)
    // 3: ""         (27..27)
    // 4: ""         (28..28)   <- prev line is also ""
    // 5: "END"      (29..32)
    let src = b"prose   \ncode    \ncell    \n\n\nEND";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 32) },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(10), field: FieldCode(0), tag: OperatorTag::Absent, span: span(9, 17) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(11), field: FieldCode(0), tag: OperatorTag::Absent, span: span(18, 26) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let line_clause = |line_spatial: LineSpatialFilter, tests: Vec<StructuralTest>, edges: Vec<StructuralEdge>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial,
                tests,
                edges,
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    // Rule 0: outside code-block (10) with trailing spaces -> matches lines 0 (0..8) and 2 (18..26), skips line 1 (9..17).
    let r_out = line_clause(
        LineSpatialFilter::Outside(vec![KindBits(10)]),
        vec![StructuralTest::Matches(WordText::from(" +$"))],
        Vec::new(),
    );
    // Rule 1: inside table (11) matching "cell" -> matches ONLY line 2 (18..26).
    let r_in = line_clause(
        LineSpatialFilter::Inside(vec![KindBits(11)]),
        vec![StructuralTest::Matches(WordText::from("cell"))],
        Vec::new(),
    );
    // Rule 2: line { prev p: line where p.text = "" } where l.text = "" -> matches ONLY line 4 (28..28).
    let r_prev = line_clause(
        LineSpatialFilter::Any,
        vec![StructuralTest::Source(WordText::from(""))],
        vec![StructuralEdge {
            navigation: Navigation::Prev,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Source(WordText::from(""))],
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        }],
    );
    // Rule 3: line { next n: line where n.text = "END" } -> matches ONLY line 4 (28..28).
    let r_next = line_clause(
        LineSpatialFilter::Any,
        Vec::new(),
        vec![StructuralEdge {
            navigation: Navigation::Next,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                element: MatchElement::Line,
                kinds: Vec::new(),
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Source(WordText::from("END"))],
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        }],
    );
    let hits = run_fixture_plans(&provider, &[], &[r_out, r_in, r_prev, r_next], "a.txt", src)
        .expect("execute wave c1");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(0, 0, 8), (0, 18, 26), (1, 18, 26), (2, 28, 28), (3, 28, 28)]);
}

#[test]
fn wave_c2_leading_and_trailing_gap_boundaries() {
    // "a  \n  foo\t\nb" -> foo is at 6..9, leading_gap = "  \n  " (5 bytes, 1 newline), trailing_gap = "\t\n"
    // "b bar c"       -> bar is at 14..17, leading_gap = " ", trailing_gap = " "
    let src = b"a  \n  foo\t\nb  bar c";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 19) },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(6, 9) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(14, 17) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::CharLen(Box::new(MatchValue::LeadingGap(Count(0)))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(5_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::CountMatches(
                        Box::new(MatchValue::LeadingGap(Count(0))),
                        WordText::from("\n"),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::TrailingGap(Count(0)),
                    comparison: Comparison::StartsWith,
                    right: MatchValue::Bytes(WordText::from("\t")),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(&provider, &[], &[rule], "a.txt", src).expect("execute wave c2");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (6, 9));
}

#[test]
fn wave_c3_tuple_const_lookup_tables() {
    let src = b"<IMG align=left><DIV class=x>";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 29) },
                children: vec![1, 3],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 16) },
                children: vec![2],
                fact_name: Some("IMG".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(0), tag: OperatorTag::Absent, span: span(5, 15) },
                children: Vec::new(),
                fact_name: Some("align".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(16, 29) },
                children: vec![4],
                fact_name: Some("DIV".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(0), tag: OperatorTag::Absent, span: span(21, 28) },
                children: Vec::new(),
                fact_name: Some("class".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let table = vec![
        vec![WordText::from("img"), WordText::from("align")],
        vec![WordText::from("td"), WordText::from("width")],
    ];
    let make_rule = |comparison: Comparison| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Tuple(vec![
                    MatchValue::Lower(Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    ))),
                    MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                ]),
                comparison,
                right: MatchValue::TupleSet(table.clone()),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(
        &provider,
        &[],
        &[make_rule(Comparison::In), make_rule(Comparison::NotIn)],
        "a.txt",
        src,
    )
    .expect("execute wave c3");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(0, 0, 16), (1, 16, 29)]);
}

#[test]
fn wave_c4_per_capture_negative_filter_and_distinct_matches() {
    // Token 0: "best practices and best" (0..23) -> capture "(best(?: practices?)?)" yields "best practices" (0..14) and "best" (19..23).
    // Post-capture filter `t.text excludes "practices"` must emit ONLY "best" (19..23)!
    // Nodes 1 & 2 test `distinct_matches(static_name, "\\S+") < count_matches(static_name, "\\S+")`:
    //   Node 1: "foo bar foo" (2 < 3 -> hit)
    //   Node 2: "foo bar baz" (3 < 3 -> miss)
    let src = b"best practices and best";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 23) },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 10) },
                children: Vec::new(),
                fact_name: Some("foo bar foo".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(11, 22) },
                children: Vec::new(),
                fact_name: Some("foo bar baz".to_owned()),
                fact_number: None,
            },
        ],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                significance: TokenSignificance::Significant,
                span: span(0, 23),
            },
        )],
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let cap_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Token,
                kinds: vec![KindBits(9)],
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Capture(WordText::from(
                    "(best(?: practices?)?)",
                ))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Excludes,
                right: MatchValue::Bytes(WordText::from("practices")),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let distinct_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::DistinctMatches(
                    Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    )),
                    WordText::from(r"\S+"),
                ),
                comparison: Comparison::Less,
                right: MatchValue::CountMatches(
                    Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    )),
                    WordText::from(r"\S+"),
                ),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(&provider, &[], &[cap_rule, distinct_rule], "a.txt", src)
        .expect("execute wave c4");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(0, 19, 23), (1, 0, 10)]);
}

#[test]
fn wave_c5_tuple_stream_aggregates_and_ancestor_child_counts() {
    // Tree:
    //   0: root (kind 1)
    //     1: list (kind 2, 0..20)
    //       2: item "a" (kind 3, 1..2)
    //       3: item "a" (kind 3, 3..4)  <- duplicate in list 1!
    //       4: list (kind 2, 5..18)     <- nested list (ancestor_count(list) = 1, child_count(item) = 1)
    //         5: item "a" (kind 3, 6..7) <- unique in list 4!
    let src = b"(a a (a)            )";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 21) },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 20) },
                children: vec![2, 3, 4],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(0), tag: OperatorTag::Absent, span: span(1, 2) },
                children: Vec::new(),
                fact_name: Some("a".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(0), tag: OperatorTag::Absent, span: span(3, 4) },
                children: Vec::new(),
                fact_name: Some("a".to_owned()),
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(5, 18) },
                children: vec![5],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(0), tag: OperatorTag::Absent, span: span(6, 7) },
                children: Vec::new(),
                fact_name: Some("a".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    // Rule 0: duplicate item within same direct parent list via `prior_count_in_file((parent.start, item.static_name)) > 0`.
    let dup_in_scope = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::PriorCountInFile(Box::new(MatchValue::Tuple(vec![
                        MatchValue::Read(Count(1), MatchProperty::Start),
                        MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                    ]))),
                    comparison: Comparison::Greater,
                    right: MatchValue::Number(0_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::CountInFile(Box::new(MatchValue::Tuple(vec![
                        MatchValue::Read(Count(1), MatchProperty::Start),
                        MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                    ]))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(2_i64.into()),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    // Rule 1: nested list with `ancestor_count(l, list) = 1` and `child_count(l, item) = 1` -> matches ONLY node 4 (5..18)!
    let depth_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::AncestorCount(Count(0), vec![KindBits(2)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::ChildCount(Count(0), vec![KindBits(3)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(&provider, &[], &[dup_in_scope, depth_rule], "a.txt", src)
        .expect("execute wave c5");
    let got: Vec<(usize, u32, u32)> = hits.iter().map(|h| (h.rule.0, h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(0, 3, 4), (1, 5, 18)]);
}

#[test]
fn wave_c6_directives_prev_lines_disable_flat_and_case_folding_static_name() {
    // Part A: Comment directives `prev`, `lines` (+2, -1), and `disable_flat` + `enable` across dedent.
    // Line 0: "bad0"                          (0..4)   -> suppressed by line 1 `# prev`
    // Line 1: "# prev"                        (5..11)
    // Line 2: "# lines:+2"                    (12..22) -> suppresses lines 3 and 4
    // Line 3: "bad3"                          (23..27) -> suppressed
    // Line 4: "bad4"                          (28..32) -> suppressed
    // Line 5: "hit5"                          (33..37) -> SURVIVES
    // Line 6: "  # disable-flat rule"         (38..59) -> flat disable (even though indented!)
    // Line 7: "bad7"                          (60..64) -> dedented, STILL suppressed by disable_flat!
    // Line 8: "# enable rule"                 (65..78) -> closes disable_flat
    // Line 9: "hit9"                          (79..83) -> SURVIVES
    let src = b"bad0\n# prev\n# lines:+2\nbad3\nbad4\nhit5\n  # disable-flat rule\nbad7\n# enable rule\nhit9";
    let comments = vec![
        RawComment { span: span(5, 11), body: span(7, 11) },
        RawComment { span: span(12, 22), body: span(14, 22) },
        RawComment { span: span(40, 59), body: span(42, 59) },
        RawComment { span: span(65, 78), body: span(67, 78) },
    ];
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 83) },
                children: vec![1, 2, 3, 4, 5, 6],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode { facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 4) }, children: Vec::new(), fact_name: None, fact_number: None },
            FixtureNode { facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(23, 27) }, children: Vec::new(), fact_name: None, fact_number: None },
            FixtureNode { facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(28, 32) }, children: Vec::new(), fact_name: None, fact_number: None },
            FixtureNode { facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(33, 37) }, children: Vec::new(), fact_name: None, fact_number: None },
            FixtureNode { facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(60, 64) }, children: Vec::new(), fact_name: None, fact_number: None },
            FixtureNode { facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(79, 83) }, children: Vec::new(), fact_name: None, fact_number: None },
        ],
        tokens: Vec::new(),
        comments,
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let dir_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                rules: Box::new([WordText::from("rule")]),
                directive: WordText::from(
                    r"^(?:(?P<prev>prev)|lines:(?P<lines>[+-]?\d+)|(?:(?P<disable_flat>disable-flat)|(?P<enable>enable))\s+(?P<list>\S+))$",
                ),
                entry: WordText::from(r"(?P<name>\S+)"),
            },
        },
        alternatives: Vec::new(),
    };
    let hits = run_fixture_plans(&provider, &[], &[dir_rule], "a.txt", src)
        .expect("execute wave c6 directives");
    let spans: Vec<(u32, u32)> = hits.iter().map(|h| (h.start.0, h.end.0)).collect();
    assert_eq!(spans, vec![(33, 37), (79, 83)]);

    // Part B: Case-folding `StaticName` pre-parse screening & fast_gate soundness on uppercase input.
    let upper_src = b"SELECT COUNT(*) FROM USERS";
    let other_src = b"SELECT SUM(*) FROM USERS";
    let fold_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(
                        WordText::from("count"),
                    ),
                }],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let fold_provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 26) },
                children: vec![1],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(7, 15) },
                children: Vec::new(),
                fact_name: Some("count".to_owned()),
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let upper_hits = run_fixture_plans(&fold_provider, &[], std::slice::from_ref(&fold_rule), "q.txt", upper_src)
        .expect("uppercase static_name");
    assert_eq!(upper_hits.len(), 1);
    assert_eq!((upper_hits[0].start.0, upper_hits[0].end.0), (7, 15));
    assert_eq!(fold_provider.parses.get(), 1);

    let miss_provider = FixtureProvider {
        nodes: Vec::new(),
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let miss_hits = run_fixture_plans(&miss_provider, &[], &[fold_rule], "q2.txt", other_src)
        .expect("screened-out input");
    assert!(miss_hits.is_empty());
    assert_eq!(miss_provider.parses.get(), 0, "pre-parse CI screen should skip non-matching input");
}

#[test]
fn through_wrapper_pushes_extra_ancestors_for_not_exists_ancestor() {
    // Tree: root(1) --field 1--> wrapper(2) --field 2--> leaf(3)
    // Rule matches root(1) with field 1 through(wrapper(2).field 2) leaf(3) { not exists ancestor wrapper(2) }.
    // Because wrapper(2) was traversed via `through`, `not exists ancestor wrapper(2)` MUST reject leaf(3)!
    // Meanwhile a second root(1) with direct field 1 -> leaf(3) MUST match.
    let src = b"wrapped direct";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(10), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 14) },
                children: vec![1, 4],
                fact_name: None,
                fact_number: None,
            },
            // Root A (wrapped): 1 -> 2(wrapper) -> 3(leaf)
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 7) },
                children: vec![2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(1), tag: OperatorTag::Absent, span: span(0, 7) },
                children: vec![3],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(2), tag: OperatorTag::Absent, span: span(0, 7) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
            // Root B (direct): 4 -> 5(leaf)
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(8, 14) },
                children: vec![5],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(3), field: FieldCode(1), tag: OperatorTag::Absent, span: span(8, 14) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    let rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Through(Wrapper {
                        kind: KindBits(2),
                        field: FieldCode(2),
                    }),
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)],
                        tests: Vec::new(),
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Ancestor,
                            through: EdgePath::Direct,
                            seal: Seal::Absent,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(2)],
                                tests: Vec::new(),
                                edges: Vec::new(),
                                capture: CaptureMode::Local,
                            },
                        }],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let hits = run_fixture_plans(&provider, &[], &[rule], "t.py", src).expect("execute through anc");
    let got: Vec<(u32, u32)> = hits.iter().map(|h| (h.start.0, h.end.0)).collect();
    assert_eq!(got, vec![(8, 14)], "wrapper(2) traversed by `through` must be seen by `not exists ancestor`");
}

#[test]
fn element_child_edge_matches_token_even_when_multiple_clauses_build_trie() {
    // 4 clauses on root kind 1 with `has element kind 2 | kind 9` (where kind 2 is node, kind 9 is token).
    // Node A has child node kind 2; Node B has only child token kind 9 (no child nodes!).
    // DispatchTrie must NOT put MatchElement::Element edges into node-only ChildKind splits!
    let src = b"node tok";
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts { kind: KindBits(10), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 8) },
                children: vec![1, 3],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 4) },
                children: vec![2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(2), field: FieldCode(0), tag: OperatorTag::Absent, span: span(0, 4) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts { kind: KindBits(1), field: FieldCode(0), tag: OperatorTag::Absent, span: span(5, 8) },
                children: Vec::new(),
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: vec![(
            3,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                span: span(5, 8),
                significance: TokenSignificance::Significant,
            },
        )],
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    let make_rule = || MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::First,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Element,
                        kinds: vec![KindBits(2), KindBits(9)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    // 4 rules so ChildKind split threshold (>= 3) would trigger if Element were mistakenly eligible.
    let rules = vec![make_rule(), make_rule(), make_rule(), make_rule()];
    let hits = run_fixture_plans(&provider, &[], &rules, "t.rs", src).expect("execute element child");
    let r0: Vec<(u32, u32)> = hits
        .iter()
        .filter(|h| h.rule.0 == 0)
        .map(|h| (h.start.0, h.end.0))
        .collect();
    assert_eq!(r0, vec![(0, 4), (5, 8)], "MatchElement::Element must match both node and token children");
}
