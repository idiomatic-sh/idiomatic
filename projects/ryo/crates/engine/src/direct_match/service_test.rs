//! End-to-end tests for stateless direct-pull matching (`direct_match`).

use super::concepts::compiler::interface::CompilerServicePort as _;
use super::concepts::{compiler, evaluator, flow_reachability, matcher};
use super::factory;
use super::interface::DirectMatchServicePort as _;
use crate::direct_walk::schema::WalkAction;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FileFlow, RawComment, ScopedAnnotation, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, GrammarClosure, KindBits, NameText, Offset, SuppressionKind,
    SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation, PolicyRequest,
    PolicyScope, Seal, Series, StructuralEdge, StructuralMatch, StructuralTest, Wrapper,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

use super::errors::DirectCompileError;
use super::schema::DirectHit;

/// Typed test execution error (zero `dyn`, zero `.expect()`).
#[derive(Debug)]
enum DirectTestError {
    /// Pack compilation failed.
    Compile(DirectCompileError),
    /// Direct execution failed.
    Walk(WalkError),
}

impl std::fmt::Display for DirectTestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
    let mut exec = factory::new(provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    Ok(exec.execute(&program, NameText::from(file), ByteSlice::from(source))?)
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

struct FixtureTree<'a>(&'a FixtureProvider);

impl SyntaxTreeServicePort for FixtureTree<'_> {
    type Node = usize;

    fn root(&self) -> Self::Node {
        0
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.0.nodes[node].facts
    }

    fn operator(
        &self,
        _node: Self::Node,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::NodeOperator {
        ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent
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

    fn tokens(
        &self,
        node: Self::Node,
        selection: ryo_language::walk::concepts::syntax_tree::schema::TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        for &(owner, tok) in &self.0.tokens {
            if owner == node {
                let keep = match selection {
                    ryo_language::walk::concepts::syntax_tree::schema::TokenSelection::All => true,
                    ryo_language::walk::concepts::syntax_tree::schema::TokenSelection::Only(
                        mask,
                    ) => mask.contains(tok.kind) == ryo_language::Flag::Raised,
                };
                if keep {
                    out.push(tok);
                }
            }
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        if property == SyntaxProperty::StaticName {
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

    fn has_token_kind(&self, kind: KindBits) -> ryo_language::Flag {
        if self.0.tokens.iter().any(|&(_, tok)| tok.kind == kind) {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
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
        _flow: ryo_language::walk::concepts::syntax_tree::schema::FlowDemand,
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
    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary::default()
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
        element: MatchElement::Node,
        kinds: vec![KindBits(3)],
        tests: vec![StructuralTest::Source(WordText::from("eval".to_owned()))],
        edges: vec![],
        capture: CaptureMode::Operand(Count(1)),
    };
    let unwrapped_arg = StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![KindBits(3)],
        tests: vec![],
        edges: vec![],
        capture: CaptureMode::Operand(Count(2)),
    };
    let root = StructuralMatch {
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
    let mut exec = factory::new(&provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);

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
            NameText::from("other/foo.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute");
    assert_eq!(wrong_path, Vec::new());
    assert_eq!(provider.parses.get(), 0);

    let missing_literal = exec
        .execute(
            &program,
            NameText::from("src/app/foo.ts"),
            ByteSlice::from(b"foo(x);\n".as_slice()),
        )
        .expect("execute");
    assert_eq!(missing_literal, Vec::new());
    assert_eq!(provider.parses.get(), 0);

    let matched = exec
        .execute(
            &program,
            NameText::from("src/app/foo.ts"),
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
            rule: WordText::from("r".to_owned()),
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
    let mut exec = factory::new(&provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let comment_hits = exec
        .execute(
            &program,
            NameText::from("src/a.ts"),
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
    let mut exec_sup = factory::new(&annotated_provider, &suppress_policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let sup_hits = exec_sup
        .execute(
            &suppress_prog,
            NameText::from("src/a.rs"),
            ByteSlice::from(attr_source.as_slice()),
        )
        .expect("execute");
    assert_eq!(sup_hits, Vec::new());
    assert_eq!(suppress_policy.prepare_calls.get(), 1);

    let rejected = sample_provider(SyntaxAcceptance::Rejected);
    let mut exec_rej = factory::new(&rejected, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let plan_unc = eval_call_plan("^src/", EmissionPolicy::Unconditional);
    let prog_unc = compiler.compile(&[], &[plan_unc]).expect("compile");
    let rej_result = exec_rej.execute(
        &prog_unc,
        NameText::from("src/a.ts"),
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
    let mut exec = factory::new(&provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let hits = exec
        .execute(
            &program,
            NameText::from("src/m.rs"),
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
    let mut exec = factory::new(&provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let hits = exec
        .execute(
            &program,
            NameText::from("src/m.rs"),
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
    let mut exec = factory::new(&provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let hits = exec
        .execute(
            &program,
            NameText::from("src/a.ts"),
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
    let mut exec = factory::new(&provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let hits = exec
        .execute(
            &program,
            NameText::from("src/b.ts"),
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
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Parent,
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                element: MatchElement::Node,
                                kinds: vec![KindBits(1)],
                                tests: vec![],
                                edges: vec![StructuralEdge {
                                    navigation: Navigation::Field(FieldCode(2)),
                                    through: EdgePath::Direct,
                                    seal: Seal::Exists,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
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
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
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
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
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
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through: EdgePath::Direct,
                    seal: Seal::First,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Field(FieldCode(2)),
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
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
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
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
    operators: Vec<ryo_language::walk::concepts::syntax_tree::schema::NodeOperator>,
    token_calls: Cell<usize>,
}

struct OpTree<'a>(&'a OpProvider);

impl SyntaxTreeServicePort for OpTree<'_> {
    type Node = usize;
    fn root(&self) -> usize {
        0
    }
    fn node(&self, node: usize) -> NodeFacts {
        self.0.nodes[node].facts
    }
    fn operator(
        &self,
        node: usize,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::NodeOperator {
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
    fn tokens(
        &self,
        _node: usize,
        _sel: ryo_language::walk::concepts::syntax_tree::schema::TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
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
    fn has_token_kind(&self, _kind: KindBits) -> ryo_language::Flag {
        ryo_language::Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }
    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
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
        _flow: ryo_language::walk::concepts::syntax_tree::schema::FlowDemand,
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
    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
            roots: Vec::new(),
            kinds: ryo_language::connection::concepts::vocabulary::types::WalkKinds(Vec::new()),
            fields: ryo_language::connection::concepts::vocabulary::types::FieldNames(Vec::new()),
            fixed: ryo_language::author::types::FixedNames(Vec::new()),
            node_kinds: Count(8),
            grammar: Vec::new(),
        }
    }
}

/// Build the 3-sibling operator/key test fixture (`"a&&b;c||d;a&&e;"`).
fn make_op_provider() -> OpProvider {
    use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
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
    let mut exec = factory::new(provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    Ok(exec.execute(
        &program,
        NameText::from("op.ts"),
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
    // Direct compilation rejects BindingDeclaration, SameSet, and FlowPath inside `or_groups`.
    let make_or_plan = |cond: MatchCondition| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![ryo_plan::pattern_plan::types::OrBranches(vec![vec![cond]])],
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
                left: MatchValue::SameSet(Count(0), Count(0)),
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
    use ryo_plan::pattern_plan::types::{EdgeKey, OrBranches};
    let provider = make_op_provider();

    // EdgeKey::Equal on After filters unequal siblings at runtime (node 3 matches node 1 "x"; node 2 "y" does not).
    let keyed_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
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
    use ryo_plan::pattern_plan::types::OrBranches;
    // File-only `where (... or ...)` rejects pre-parse with 0 parses and 0 fact reads (full dormancy).
    let dormant_provider = sparse_grammar_fixture();
    let file_or_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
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
    let mut exec = factory::new(&dormant_provider, &policy, matcher::factory::new(QuietKit), evaluator::factory::new(QuietKit, flow_reachability::factory::new(QuietKit)), QuietKit);
    let mut run_profile = super::schema::ExecutionProfile::from(&program);
    let hits = exec.execute_profiled(
        &program,
        NameText::from("src/other.ts"),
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
    use ryo_plan::pattern_plan::types::EdgeKey;

    // P0-1: Cyclic EdgeKey dependencies fail loudly at compile time (zero fallback).
    let cyclic_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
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
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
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
    use ryo_plan::pattern_plan::types::EdgeKey;

    // P0-1b: Single-edge self-dependent keyed edge fails loudly at compile time (never reaches runtime).
    let self_dep_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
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
    let mut dst = crate::direct_match::schema::ExecutionProfile::default();
    let src = crate::direct_match::schema::ExecutionProfile {
        per_rule_dispatches: vec![Count(3), Count(7)],
        per_rule_hits: vec![Count(1), Count(2)],
        per_rule_emitted: vec![Count(0), Count(1)],
        ..crate::direct_match::schema::ExecutionProfile::default()
    };
    dst += &src;
    assert_eq!(dst.per_rule_dispatches, vec![Count(3), Count(7)]);
    assert_eq!(dst.per_rule_hits, vec![Count(1), Count(2)]);
    assert_eq!(dst.per_rule_emitted, vec![Count(0), Count(1)]);
}

#[test]
fn ordered_file_or_groups_reject_pre_parse_with_zero_facts() -> Result<(), DirectTestError> {
    use ryo_plan::pattern_plan::types::OrBranches;
    // P1-1: Ordered file-only disjunction (`file < "a" or file > "z"`) rejects pre-parse with 0 parses/facts.
    let provider = sparse_grammar_fixture();
    let ordered_file_or = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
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
