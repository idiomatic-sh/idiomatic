//! Contract, dormancy, preorder-walk, and pure-fact proofs for `SyntaxTreeTsGoAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderVisitorServicePort, PreorderWalkServicePort as _,
    SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, NodeLookup, NodeOperator, SemanticEdge, SiblingEdges,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, MeasurementCount, NameText, Offset,
    OutcomeName, PointName, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::{Arc, Mutex};

/// Recorder capturing entered instrumentation point names.
#[derive(Clone, Default)]
struct PointRecorder(Arc<Mutex<Vec<&'static str>>>);

impl Instruments for PointRecorder {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.0
            .lock()
            .expect("lock recorder")
            .push(<&str>::from(point));
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Bind a session through `SyntaxTreeOutboundPort` and open one file.
fn open_outbound<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(file, source)
}

/// Preorder visitor checking balanced enter/leave, `enter_ancestor`, leaf fast path, and `SkipSubtree`.
struct BalanceVisitor {
    enters: usize,
    ancestor_enters: usize,
    leaves: usize,
    leaf_visits: usize,
    skip_kind: KindBits,
    ancestor_kind: KindBits,
}

impl<N: Copy + Eq> PreorderVisitorServicePort<N> for BalanceVisitor {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if kind == self.skip_kind {
            NodeInterest::SkipSubtree
        } else if kind == self.ancestor_kind {
            NodeInterest::AncestorsOnly
        } else {
            NodeInterest::Visit
        }
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        <Self as PreorderVisitorServicePort<N>>::interest(self, kind)
    }

    fn enter(&mut self, _node: N, _facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.enters += 1;
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, _node: N, _kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.ancestor_enters += 1;
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: N) {
        self.leaves += 1;
    }

    fn visit_leaf(&mut self, _node: N, _facts: NodeFacts) -> Result<(), WalkError> {
        self.leaf_visits += 1;
        Ok(())
    }
}

/// Consumer testing pure Go syntax facts, operators, qualified names, bindings, and preorder walk.
#[derive(Default)]
struct FactsConsumer {
    summary: String,
}

struct FactsWalk<'a, T>(&'a mut FactsConsumer, &'a T);

impl<'a, T> From<(&'a mut FactsConsumer, &'a T)> for FactsWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FactsConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from((_consumer, _lexical): (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for FactsConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactsWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

/// Observed identifier binding and semantic-edge counters in `demo.go`.
#[derive(Default)]
struct IdentChecks {
    unused_param: usize,
    used_param: usize,
    decl_edge: usize,
    shadow_edge: usize,
}

/// Observed non-identifier fact counters in `demo.go`.
#[derive(Default)]
struct FactChecks {
    qualified_fmt: usize,
    shadowed_fmt: usize,
    ctx_type: usize,
    decoded_string: usize,
    int_one: usize,
    add_assign_op: usize,
}

/// Inspect one Go identifier node for binding facts and O(1) `semantic_edge` anchors.
fn check_ident<T>(tree: &T, node: T::Node, checks: &mut IdentChecks) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let name = tree.fact(node, SyntaxProperty::StaticName)?;
    let name_bytes = tree.with_fact_bytes(node, SyntaxProperty::StaticName, <[u8]>::to_vec)?;
    if let SyntaxValue::Text(text) = &name {
        assert_eq!(
            name_bytes,
            ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch::Found(
                text.as_bytes().to_vec()
            )
        );
    }
    let access = tree.fact(node, SyntaxProperty::BindingAccess)?;
    let reads = tree.fact(node, SyntaxProperty::BindingReads)?;
    let state = tree.fact(node, SyntaxProperty::BindingState)?;
    if name == SyntaxValue::Text("unused".into())
        && access == SyntaxValue::BindingAccess(BindingAccess::Declaration)
        && reads == SyntaxValue::Number(0_i64.into())
        && state == SyntaxValue::BindingState(BindingState::UniqueDeclaration)
    {
        checks.unused_param += 1;
    }
    if name == SyntaxValue::Text("used".into())
        && access == SyntaxValue::BindingAccess(BindingAccess::Declaration)
        && reads == SyntaxValue::Number(1_i64.into())
    {
        checks.used_param += 1;
    }
    if name == SyntaxValue::Text("msg".into())
        && access == SyntaxValue::BindingAccess(BindingAccess::Read)
    {
        assert_eq!(
            tree.has_semantic_edge(node, SemanticEdge::Declaration),
            Flag::Raised
        );
        let mut ancs = Vec::new();
        if let NodeLookup::Found(decl_node) =
            tree.semantic_edge_with_ancestors(node, SemanticEdge::Declaration, &mut ancs)
        {
            assert_eq!(
                tree.node_kind(decl_node),
                syntax_types::kind_bits(Kind::Node(Node::ShortVarDeclaration))
            );
            assert!(ancs.first().copied() == Some(tree.root()));
            checks.decl_edge += 1;
        }
    }
    if name == SyntaxValue::Text("f".into())
        && access == SyntaxValue::BindingAccess(BindingAccess::Declaration)
    {
        assert_eq!(
            tree.has_semantic_edge(node, SemanticEdge::Shadowed),
            Flag::Raised
        );
        let mut ancs = Vec::new();
        if let NodeLookup::Found(outer_decl) =
            tree.semantic_edge_with_ancestors(node, SemanticEdge::Shadowed, &mut ancs)
        {
            assert_eq!(
                tree.node_kind(outer_decl),
                syntax_types::kind_bits(Kind::Node(Node::ImportSpec))
            );
            assert!(ancs.first().copied() == Some(tree.root()));
            checks.shadow_edge += 1;
        }
    }
    Ok(())
}

/// Inspect one non-identifier Go AST node for pure syntax facts.
fn check_node_facts<T>(
    tree: &T,
    node: T::Node,
    kind: KindBits,
    checks: &mut FactChecks,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if kind == syntax_types::kind_bits(Kind::Node(Node::SelectorExpression)) {
        use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
        let qn = tree.fact(node, SyntaxProperty::QualifiedName)?;
        let qn_bytes = tree.with_fact_bytes(node, SyntaxProperty::QualifiedName, <[u8]>::to_vec)?;
        if qn == SyntaxValue::Text("fmt.Sprintf".into()) {
            assert_eq!(qn_bytes, FactBytesMatch::Found(b"fmt.Sprintf".to_vec()));
            checks.qualified_fmt += 1;
        } else if qn == SyntaxValue::Absent {
            assert_eq!(qn_bytes, FactBytesMatch::Absent);
            checks.shadowed_fmt += 1;
        } else {
            // Other selector expressions.
        }
    } else if kind == syntax_types::kind_bits(Kind::Node(Node::QualifiedType)) {
        if tree.fact(node, SyntaxProperty::QualifiedName)?
            == SyntaxValue::Text("context.Context".into())
        {
            assert_eq!(
                tree.with_fact_bytes(node, SyntaxProperty::QualifiedName, <[u8]>::to_vec)?,
                ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch::Found(
                    b"context.Context".to_vec()
                )
            );
            checks.ctx_type += 1;
        }
    } else if kind == syntax_types::kind_bits(Kind::Node(Node::InterpretedStringLiteral)) {
        if tree.fact(node, SyntaxProperty::StringDecoded)?
            == SyntaxValue::Text("hello\nworld".into())
        {
            assert_eq!(
                tree.with_fact_bytes(node, SyntaxProperty::StringDecoded, <[u8]>::to_vec)?,
                ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch::Found(
                    b"hello\nworld".to_vec()
                )
            );
            checks.decoded_string += 1;
        }
    } else if kind == syntax_types::kind_bits(Kind::Node(Node::IntLiteral)) {
        if tree.fact(node, SyntaxProperty::NumericValue)? == SyntaxValue::Number(1_i64.into()) {
            assert_eq!(
                tree.with_fact_bytes(node, SyntaxProperty::NumericDigits, <[u8]>::to_vec)?,
                ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch::Found(
                    b"1".to_vec()
                )
            );
            checks.int_one += 1;
        }
    } else if kind == syntax_types::kind_bits(Kind::Node(Node::AssignmentStatement)) {
        if let NodeOperator::Present { kind: op_kind, .. } = tree.operator(node)
            && op_kind == syntax_types::kind_bits(Kind::Token(Token::AddAssign))
        {
            checks.add_assign_op += 1;
        }
        assert!(matches!(
            tree.field_child(node, FieldCode::from(Role::Left)),
            FieldChild::Single(_)
        ));
    } else {
        // Other AST kinds.
    }
    Ok(())
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactsWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = BalanceVisitor {
            enters: 0,
            ancestor_enters: 0,
            leaves: 0,
            leaf_visits: 0,
            skip_kind: syntax_types::kind_bits(Kind::Node(Node::ImportDeclaration)),
            ancestor_kind: syntax_types::kind_bits(Kind::Node(Node::Block)),
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        assert_eq!(visitor.enters + visitor.ancestor_enters, visitor.leaves);
        assert!(visitor.ancestor_enters > 0);
        assert!(visitor.leaf_visits > 0);
        let masks = self.1.token_kind_masks();
        assert_eq!(
            masks.availability,
            ryo_language::walk::concepts::syntax_tree::schema::MaskAvailability::Supported
        );
        let mask = masks.present;
        assert_eq!(
            mask[syntax_types::kind_bits(Kind::Token(Token::AddAssign))],
            Flag::Raised
        );
        assert_eq!(
            self.1.logical_line_end(Offset::from(7_u32)),
            Offset::from(7_u32)
        );

        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        let mut fact_checks = FactChecks::default();
        let mut ident_checks = IdentChecks::default();
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));

        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == ident_kind {
                check_ident(self.1, node, &mut ident_checks)?;
            } else {
                check_node_facts(self.1, node, facts.kind, &mut fact_checks)?;
            }
            children.clear();
            self.1.children(node, &mut children);
            if let Some(&first) = children.first()
                && children.len() > 1
            {
                assert_eq!(self.1.sibling_edges(first), SiblingEdges::NoPrev);
            }
            for child in children.iter().rev().copied() {
                stack.push(child);
            }
        }

        assert_ne!(fact_checks.qualified_fmt, 0);
        assert_ne!(fact_checks.shadowed_fmt, 0);
        assert_ne!(fact_checks.ctx_type, 0);
        assert_ne!(fact_checks.decoded_string, 0);
        assert_ne!(fact_checks.int_one, 0);
        assert_ne!(fact_checks.add_assign_op, 0);
        assert_ne!(ident_checks.unused_param, 0);
        assert_ne!(ident_checks.used_param, 0);
        assert_ne!(ident_checks.decl_edge, 0);
        assert_ne!(ident_checks.shadow_edge, 0);
        self.0.summary = String::from("facts_ok");
        Ok(())
    }
}

/// Consumer verifying zero lazy passes execute when only walking nodes.
#[derive(Default)]
struct DormancyConsumer {
    visited: usize,
}

struct DormancyWalk<'a, T>(&'a mut DormancyConsumer, &'a T);

impl<'a, T> From<(&'a mut DormancyConsumer, &'a T)> for DormancyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DormancyConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DormancyConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DormancyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DormancyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            assert!(facts.span.start <= facts.span.end);
            self.0.visited += 1;
            children.clear();
            self.1.children(node, &mut children);
            for child in children.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

/// Construct a Go outbound adapter wired to native zero-copy bindings.
fn make_adapter<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    super::factory::new(instruments)
}

fn run_shared_contract() -> Result<&'static str, WalkError> {
    let adapter = make_adapter(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer::default();
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("ok.go"),
        ByteSlice::from(b"package p\n".as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    Ok("contract_ok")
}

fn run_go_facts() -> Result<&'static str, WalkError> {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = FactsConsumer::default();
    let src = br#"package demo

import (
    "context"
    f "fmt"
)

func run(ctx context.Context, used int, unused int) string {
    used += 1
    msg := f.Sprintf("hello\nworld")
    func() {
        f := ctx
        _ = f.Err()
    }()
    return msg
}
"#;
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("demo.go"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.summary, "facts_ok");
    Ok("facts_ok")
}

fn run_lazy_dormancy() -> Result<&'static str, WalkError> {
    let recorder = PointRecorder::default();
    let adapter = make_adapter(recorder.clone());
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer::default();
    let src = b"package p\n\nfunc f(x int) int { return x + 1 }\n";
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("pure.go"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.visited > 5);
    let points = recorder.0.lock().expect("lock recorder");
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].rsplit('.').next(), Some("storage"));
    assert_eq!(points[1].rsplit('.').next(), Some("parse"));
    Ok("dormant")
}

fn run_syntax_error() -> Result<&'static str, WalkError> {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer::default();
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("broken.go"),
        ByteSlice::from(b"package main\nfunc ( {\n".as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    Ok("unexpected")
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("satisfies_shared_syntax_tree_contract"),
        word: Word::Succeeds,
        input: || run_shared_contract,
        expect: Expect::Value("contract_ok"),
    },
    Case {
        name: CaseName("resolves_pure_go_facts_and_preorder_walk"),
        word: Word::Succeeds,
        input: || run_go_facts,
        expect: Expect::Value("facts_ok"),
    },
    Case {
        name: CaseName("keeps_lazy_passes_dormant_during_pure_node_walk"),
        word: Word::Succeeds,
        input: || run_lazy_dormancy,
        expect: Expect::Value("dormant"),
    },
    Case {
        name: CaseName("rejects_malformed_go_syntax"),
        word: Word::Refuses,
        input: || run_syntax_error,
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn subject(run: Input) -> Result<Value, Failure> {
    run()
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&make_adapter(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn capabilities_declare_verbatim_or_backslash_escaped_static_names() {
    use ryo_language::walk::concepts::syntax_tree_provider::interface::{
        RawNameNormalization, SyntaxTreeProviderServicePort as _,
    };

    let provider = crate::factory::new(QuietKit);
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
}

#[test]
#[should_panic(expected = "invalid GoNode index 999999")]
fn r6_20_invalid_go_node_lookup_fails_loudly_instead_of_fabricating_source_file() {
    use super::adapter::{SyntaxTreeTsGoAdapter, TsGoTreeService};
    use super::schemas;
    use super::types::{GoNode, SourceText, TsGoTreeInput};
    use ryo_parser::{ParserSessionServicePort as _, ParserSource};
    use ryo_parser_go::{GoParser, GoParserSession};

    let src = "package p\n";
    let mut storage = SyntaxTreeTsGoAdapter::new(QuietKit).storage();
    let summary = {
        let mut session = GoParserSession::from((&GoParser, &mut storage.parser));
        let parsed = session
            .parse(ParserSource::from(src))
            .expect("parse valid Go source");
        parsed.extra
    };
    let flat_tree = storage.parser.tree().expect("valid flat tree");
    let nodes = flat_tree.as_slice();
    let root_node = nodes[0];
    let kit = QuietKit;
    let tree = TsGoTreeService::from(TsGoTreeInput {
        nodes,
        root_node,
        parents: storage.parser.parents(),
        operators: storage.parser.operators(),
        tokens: storage.parser.tokens(),
        token_kinds: schemas::build_token_mask(summary),
        source: SourceText(src),
        instruments: &kit,
        bindings: &mut storage.bindings,
        comments: &mut storage.comments,
    });
    let _facts = tree.node(GoNode(999_999_u32));
}

#[test]
fn r6_18_index_call_records_value_binding_reads_on_callee_and_index() {
    struct IndexCallCheck {
        fs_reads: i64,
        i_reads: i64,
        saw_index_expr: bool,
    }
    struct IndexCallWalk<'a, T>(&'a mut IndexCallCheck, &'a T);
    impl<'a, T> From<(&'a mut IndexCallCheck, &'a T)> for IndexCallWalk<'a, T> {
        fn from((check, tree): (&'a mut IndexCallCheck, &'a T)) -> Self {
            Self(check, tree)
        }
    }
    impl TreeConsumerServicePort for IndexCallCheck {
        fn finish_unreported(&mut self) {}
        fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
        type Walk<'a, T: SyntaxTreeServicePort + 'a>
            = IndexCallWalk<'a, T>
        where
            Self: 'a;
        type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
            = NoopLexicalWalk
        where
            Self: 'a;
    }
    impl<T: SyntaxTreeServicePort> TreeWalkServicePort for IndexCallWalk<'_, T> {
        fn run(&mut self) -> Result<(), WalkError> {
            let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
            let index_kind = syntax_types::kind_bits(Kind::Node(Node::IndexExpression));
            let mut stack = vec![self.1.root()];
            let mut children = Vec::new();
            while let Some(node) = stack.pop() {
                let facts = self.1.node(node);
                if facts.kind == index_kind {
                    self.0.saw_index_expr = true;
                }
                if facts.kind == ident_kind
                    && let SyntaxValue::Text(name) =
                        self.1.fact(node, SyntaxProperty::StaticName)?
                    && self.1.fact(node, SyntaxProperty::BindingAccess)?
                        == SyntaxValue::BindingAccess(BindingAccess::Read)
                {
                    if name == "fs" {
                        self.0.fs_reads += 1_i64;
                    } else if name == "i" {
                        self.0.i_reads += 1_i64;
                    } else {
                        // Other identifier.
                    }
                }
                children.clear();
                self.1.children(node, &mut children);
                for child in children.iter().rev().copied() {
                    stack.push(child);
                }
            }
            Ok(())
        }
    }

    let src = "package p\nfunc f(fs []func(), i int) { fs[i]() }\n";
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut check = IndexCallCheck {
        fs_reads: 0_i64,
        i_reads: 0_i64,
        saw_index_expr: false,
    };
    let status = open_outbound(
        &adapter,
        &mut check,
        &mut storage,
        NameText::from("index_call.go"),
        ByteSlice::from(src.as_bytes()),
    )
    .expect("parse index call");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(check.saw_index_expr, "fs[i]() must emit IndexExpression");
    assert_eq!(check.fs_reads, 1_i64, "fs must have 1 value Read");
    assert_eq!(check.i_reads, 1_i64, "i must have 1 value Read");
}
