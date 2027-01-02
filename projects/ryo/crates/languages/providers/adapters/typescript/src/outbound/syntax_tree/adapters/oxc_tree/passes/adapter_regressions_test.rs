//! Token-ownership, operator-parity, early-syntax, deep-walk, and qualified-name regressions for `oxc_tree`.

use super::super::factory as oxc_tree_factory;
use super::super::schemas;
use super::super::types::OxcNode;
use super::adapter_probe_test::{self, NoopLex, UnitDecoder};
use super::{children, imports};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use core::fmt::Write as _;
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, NodeFacts, NodeInterest, NodeList, NodeOperator, SyntaxFactBytesView,
    SyntaxTokenList, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use std::thread::{self, Builder};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

macro_rules! impl_tree_consumer {
    ($consumer:ty, $walk:ident) => {
        impl<'a, T> From<(&'a mut $consumer, &'a T)> for $walk<'a, T> {
            fn from((consumer, tree): (&'a mut $consumer, &'a T)) -> Self {
                Self(consumer, tree)
            }
        }
        impl TreeConsumerServicePort for $consumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

            fn finish_unreported(&mut self) {}
            fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
            type Walk<'a, T: SyntaxTreeServicePort + 'a>
                = $walk<'a, T>
            where
                Self: 'a;
            type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
                = NoopLex
            where
                Self: 'a;
        }
    };
}

/// Consumer verifying contextual `has_token_kind` and strict child-excluding token ownership.
#[derive(Default)]
struct OwnershipConsumer {
    summary: String,
}
struct OwnershipWalk<'a, T>(&'a mut OwnershipConsumer, &'a T);
impl_tree_consumer!(OwnershipConsumer, OwnershipWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OwnershipWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_tok = syntax_types::kind_bits(Kind::Token(Token::Identifier));
        let block_tok = syntax_types::kind_bits(Kind::Token(Token::Block));
        let debugger_node = syntax_types::kind_bits(Kind::Node(Node::DebuggerStatement));
        let ident_node = syntax_types::kind_bits(Kind::Node(Node::Identifier));

        assert_eq!(self.1.has_token_kind(ident_tok), Flag::Raised);
        assert_eq!(self.1.has_token_kind(block_tok), Flag::Raised);

        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        let mut saw_debugger_comment = false;
        let mut saw_this_param = false;
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == debugger_node {
                let mut all_toks = SyntaxTokenList(Vec::new());
                self.1.tokens(node, TokenSelection::All, &mut all_toks);
                assert!(all_toks.0.iter().any(|tok| tok.kind == block_tok));
                let mut mask = EMPTY_KIND_MASK;
                mask.extend([block_tok]);
                let mut only_block = SyntaxTokenList(Vec::new());
                self.1
                    .tokens(node, TokenSelection::Only(mask), &mut only_block);
                assert_eq!(only_block.0.len(), 1);
                assert_eq!(only_block.0[0].kind, block_tok);
                saw_debugger_comment = true;
            }
            children.0.clear();
            self.1.children(node, &mut children);
            if facts.kind == ident_node && !children.0.is_empty() {
                let mut toks = SyntaxTokenList(Vec::new());
                self.1.tokens(node, TokenSelection::All, &mut toks);
                for &child in &children.0 {
                    let child_span = self.1.node(child).span;
                    assert!(
                        toks.0.iter().all(|tok| tok.span.end <= child_span.start
                            || tok.span.start >= child_span.end)
                    );
                }
                saw_this_param = true;
            }
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        assert!(saw_debugger_comment);
        assert!(saw_this_param);
        let root_scope = self.1.fact(self.1.root(), SyntaxProperty::ScopeId)?;
        assert_eq!(root_scope, SyntaxValue::Number(0_i64.into()));
        let root_flow = self.1.fact(self.1.root(), SyntaxProperty::FlowReachable)?;
        assert_eq!(root_flow, SyntaxValue::Number(1_i64.into()));
        self.0.summary = String::from("ownership_ok");
        Ok(())
    }
}

#[derive(Default)]
struct ContextualKindConsumer {
    summary: String,
}
struct ContextualKindWalk<'a, T>(&'a mut ContextualKindConsumer, &'a T);
impl_tree_consumer!(ContextualKindConsumer, ContextualKindWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ContextualKindWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_tok = syntax_types::kind_bits(Kind::Token(Token::Identifier));
        assert_eq!(self.1.has_token_kind(ident_tok), Flag::Raised);
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        let mut toks = SyntaxTokenList(Vec::new());
        while let Some(node) = stack.pop() {
            toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            for tok in &toks.0 {
                assert_eq!(self.1.has_token_kind(tok.kind), Flag::Raised);
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        self.0.summary = String::from("contextual_ok");
        Ok(())
    }
}

struct OperatorParityConsumer {
    checked: usize,
    matched: usize,
}
struct OperatorParityWalk<'a, T>(&'a mut OperatorParityConsumer, &'a T);
impl_tree_consumer!(OperatorParityConsumer, OperatorParityWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OperatorParityWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut toks = SyntaxTokenList(Vec::new());
        let op_field = FieldCode::from(Field::Operator);
        for (node, _facts) in adapter_probe_test::collect_nodes(self.1) {
            toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            let expected = toks
                .0
                .iter()
                .find(|tok| tok.field == op_field)
                .map(|tok| (tok.kind, tok.field, tok.span));
            let actual = match self.1.operator(node) {
                NodeOperator::Absent => None,
                NodeOperator::Present { kind, field, span } => Some((kind, field, span)),
            };
            assert_eq!(actual, expected, "operator() must match tokens() exactly");
            self.0.checked += 1;
            if actual.is_some() {
                self.0.matched += 1;
            }
        }
        Ok(())
    }
}

/// Verify `({true: 1})` & `({null: 1})` isolated contextual bitsets, Program NodeId(0), `debugger /* note */;` trivia, and `this: Foo` ownership.
fn run_token_ownership_regressions() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    for isolated in [b"({true: 1});".as_slice(), b"({null: 1});".as_slice()] {
        let mut ctx_consumer = ContextualKindConsumer::default();
        let status = adapter_probe_test::open_outbound(
            &adapter,
            &mut ctx_consumer,
            &mut storage,
            NameText::from("isolated.ts"),
            ByteSlice::from(isolated),
        )?;
        assert_eq!(status, SyntaxAcceptance::Accepted);
        assert_eq!(ctx_consumer.summary, "contextual_ok");
    }
    let mut consumer = OwnershipConsumer::default();
    let source = b"({true: 1});\ndebugger /* note */;\nfunction f(this: Foo) {}\n";
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("ownership.ts"),
        ByteSlice::from(source.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.summary, "ownership_ok");

    let op_source = b"class C { #x = 1; m(a: any, b: any) { return ((a) /* && */) && (b) || (a // +\n + b) && (!a) && (typeof b) && (++a) && ((b)++) && (#x in this) && (a += b); } }\n";
    let mut op_consumer = OperatorParityConsumer {
        checked: 0,
        matched: 0,
    };
    let op_status = adapter_probe_test::open_outbound(
        &adapter,
        &mut op_consumer,
        &mut storage,
        NameText::from("operators.ts"),
        ByteSlice::from(op_source.as_slice()),
    )?;
    assert_eq!(op_status, SyntaxAcceptance::Accepted);
    assert!(op_consumer.matched >= 10);
    Ok("ownership_ok")
}

/// Consumer capturing syntax diagnostic spans emitted during parse / early-syntax rejection.
#[derive(Default)]
struct DiagnosticConsumer {
    /// Emitted diagnostic byte spans.
    spans: Vec<ByteSpan>,
    /// Number of accepted tree walks completed.
    walks: usize,
}

/// Bound walk session for `DiagnosticConsumer`.
struct DiagnosticWalk<'a, T>(&'a mut DiagnosticConsumer, &'a T);

impl<'a, T> From<(&'a mut DiagnosticConsumer, &'a T)> for DiagnosticWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DiagnosticConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DiagnosticConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.spans.push(span);
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DiagnosticWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DiagnosticWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root_span = self.1.node(self.1.root()).span;
        assert!(root_span.start <= root_span.end);
        self.0.walks += 1;
        Ok(())
    }
}

/// Verify parser and pure-AST early syntax errors reject cleanly without invoking `oxc_semantic`.
fn run_parse_syntax_errors() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    for (file, src) in [
        ("empty_parens.js", b"();\n".as_slice()),
        (
            "broken_import.ts",
            b"import foo = require(`foo`);\n".as_slice(),
        ),
        ("generic_arrow.js", b"const c = <T,>(x) => x;\n".as_slice()),
        (
            "conway.js",
            b"\"use strict\";\nfunction step(a, a) { return a; }\n".as_slice(),
        ),
        (
            "strict.mjs",
            b"export function f(x, x) { return x; }\n".as_slice(),
        ),
        (
            "dupe_member.ts",
            b"class A { foo() {} foo() {} }\n".as_slice(),
        ),
        (
            "strict_with.ts",
            b"function f(o) { with (o) {} }\n".as_slice(),
        ),
        ("early_dup.ts", b"let dup = 1; let dup = 2;\n".as_slice()),
    ] {
        let mut consumer = DiagnosticConsumer::default();
        let res = adapter_probe_test::open_outbound(
            &adapter,
            &mut consumer,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src),
        );
        assert_eq!(
            res,
            Err(WalkError::Rejected),
            "expected rejection for {file}"
        );
        assert_ne!(consumer.spans.len(), 0);
        assert_eq!(consumer.walks, 0);
    }

    for (file, src) in [
        ("sloppy.js", b"function f(a, a) { return a; }\n".as_slice()),
        (
            "valid.ts",
            b"export function f(a: number) { return a + 1; }\n".as_slice(),
        ),
    ] {
        let mut valid_consumer = DiagnosticConsumer::default();
        let res_valid = adapter_probe_test::open_outbound(
            &adapter,
            &mut valid_consumer,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src),
        )?;
        assert_eq!(res_valid, SyntaxAcceptance::Accepted);
        assert_eq!(valid_consumer.spans.len(), 0);
        assert_eq!(valid_consumer.walks, 1);
    }
    Ok("parse_syntax_ok")
}

struct QNameConsumer {
    names: Vec<SyntaxValue>,
}
struct QNameWalk<'a, T>(&'a mut QNameConsumer, &'a T);
impl_tree_consumer!(QNameConsumer, QNameWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for QNameWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let member_kind = syntax_types::kind_bits(Kind::Node(Node::MemberExpression));
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind == ident_kind || info.kind == member_kind {
                let val = self.1.fact(node, SyntaxProperty::QualifiedName)?;
                if val != SyntaxValue::Absent {
                    self.0.names.push(val);
                }
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for &child in children.0.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

struct OpConsumer {
    src: &'static str,
    ops: Vec<String>,
}
struct OpWalk<'a, T>(&'a mut OpConsumer, &'a T);
impl_tree_consumer!(OpConsumer, OpWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OpWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        for &(node, _) in &adapter_probe_test::collect_nodes(self.1) {
            if let NodeOperator::Present { span, .. } = self.1.operator(node) {
                let lo = usize::try_from(u32::from(span.start)).unwrap_or(0);
                let hi = usize::try_from(u32::from(span.end)).unwrap_or(0);
                if let Some(slice) = self.0.src.get(lo..hi) {
                    self.0.ops.push(slice.to_owned());
                }
            }
        }
        Ok(())
    }
}

/// Verify `SyntaxProperty::QualifiedName` resolves ES imports and respects local shadowing.
fn run_qualified_name_imports() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = QNameConsumer { names: Vec::new() };
    let src = b"import { readFile as rf } from 'fs';\nimport * as p from 'path';\nrf();\np.join();\nfunction f(rf: any) { rf(); }\n";
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("qname.ts"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(
        consumer.names,
        vec![
            SyntaxValue::Text("fs.readFile".into()),
            SyntaxValue::Text("path.join".into()),
            SyntaxValue::Text("path".into()),
            SyntaxValue::Text("rf".into()),
        ]
    );

    let op_src = "a // c\u{2028} < b;\nc // d\u{2029} === d;\n";
    let mut op_consumer = OpConsumer {
        src: op_src,
        ops: Vec::new(),
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut op_consumer,
            &mut storage,
            NameText::from("u2028.ts"),
            ByteSlice::from(op_src.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(op_consumer.ops, vec!["<", "==="]);
    Ok("qname_ok")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeepWalkEvent {
    Enter(KindBits, ByteSpan),
    EnterAncestor(KindBits),
    Leaf(KindBits, ByteSpan),
    Leave(KindBits),
}

struct DeepTraceVisitor<'a, T> {
    tree: &'a T,
    events: Vec<DeepWalkEvent>,
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for DeepTraceVisitor<'_, T> {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, _node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.events
            .push(DeepWalkEvent::Enter(facts.kind, facts.span));
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: T::Node,
        kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        self.events.push(DeepWalkEvent::EnterAncestor(kind));
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: T::Node) {
        self.events
            .push(DeepWalkEvent::Leave(self.tree.node_kind(node)));
    }

    fn visit_leaf(&mut self, _node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.events
            .push(DeepWalkEvent::Leaf(facts.kind, facts.span));
        Ok(())
    }
}

struct DeepTraceConsumer {
    events: Vec<DeepWalkEvent>,
}
struct DeepTraceWalk<'a, T>(&'a mut DeepTraceConsumer, &'a T);
impl_tree_consumer!(DeepTraceConsumer, DeepTraceWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeepTraceWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = DeepTraceVisitor {
            tree: self.1,
            events: Vec::new(),
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.events = visitor.events;
        Ok(())
    }
}

fn reference_oxc_preorder(root: OxcNode<'_>, len: Offset) -> Vec<DeepWalkEvent> {
    enum Step<'a> {
        Enter(OxcNode<'a>),
        Leave(KindBits),
    }
    let mut events = Vec::new();
    let mut stack = vec![Step::Enter(root)];
    let mut kids = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            Step::Leave(kind) => events.push(DeepWalkEvent::Leave(kind)),
            Step::Enter(node) => {
                let kind = syntax_types::kind_bits(Kind::Node(node.node));
                if node.leaf == Flag::Raised {
                    events.push(DeepWalkEvent::Leaf(kind, node.span));
                    continue;
                }
                events.push(DeepWalkEvent::Enter(kind, node.span));
                stack.push(Step::Leave(kind));
                kids.clear();
                children::push_children(node, len, &mut kids);
                for child in kids.iter().rev().copied() {
                    stack.push(Step::Enter(child));
                }
            }
        }
    }
    events
}

struct BytesAndFactQName {
    pairs: Vec<(String, String)>,
}
struct BytesAndFactWalk<'a, T>(&'a mut BytesAndFactQName, &'a T);
impl_tree_consumer!(BytesAndFactQName, BytesAndFactWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BytesAndFactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let member_kind = syntax_types::kind_bits(Kind::Node(Node::MemberExpression));
        for &(node, info) in &adapter_probe_test::collect_nodes(self.1) {
            if info.kind == ident_kind || info.kind == member_kind {
                let fact_val = self.1.fact(node, SyntaxProperty::QualifiedName)?;
                let bytes_val = self.1.fact_bytes(node, SyntaxProperty::QualifiedName)?;
                match (fact_val, SyntaxFactBytesView::from(&bytes_val)) {
                    (SyntaxValue::Text(text), SyntaxFactBytesView::Bytes(bytes)) => {
                        let from_bytes = str::from_utf8(<&[u8]>::from(bytes))
                            .expect("utf8 qname")
                            .to_owned();
                        self.0.pairs.push((text.to_string(), from_bytes));
                    }
                    (SyntaxValue::Absent, SyntaxFactBytesView::Absent) => {}
                    (left, right) => {
                        panic!("QualifiedName fact/bytes mismatch: {left:?} vs {right:?}")
                    }
                }
            }
        }
        Ok(())
    }
}

fn run_deep_member_chain_512kib() -> Result<Value, Failure> {
    const DEPTH: usize = 4_000_usize;
    let mut source = String::with_capacity(DEPTH * 2_usize + 4_usize);
    source.push('x');
    for _ in 0_usize..DEPTH {
        source.push_str(".a");
    }
    source.push_str(";\n");

    let allocator = Allocator::new();
    let parsed = Parser::new(&allocator, &source, SourceType::ts())
        .with_options(schemas::parse_options())
        .parse();
    assert!(!parsed.panicked && parsed.diagnostics.is_empty());

    let len = Offset::from(u32::try_from(source.len()).expect("len fits u32"));
    let root = schemas::root_node(&parsed.program, len);
    let expected = reference_oxc_preorder(root, len);
    let member_kind = syntax_types::kind_bits(Kind::Node(Node::MemberExpression));

    let source_bytes = source.as_bytes();
    thread::scope(|scope| {
        let handle = Builder::new()
            .name(String::from("ts-deep-walk"))
            .stack_size(512_usize * 1_024_usize)
            .spawn_scoped(scope, || {
                let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
                let mut storage = adapter.storage();
                let mut consumer = DeepTraceConsumer { events: Vec::new() };
                let status = adapter_probe_test::open_outbound(
                    &adapter,
                    &mut consumer,
                    &mut storage,
                    NameText::from("deep_member.ts"),
                    ByteSlice::from(source_bytes),
                )
                .expect("iterative deep walk succeeds without stack overflow");
                assert_eq!(status, SyntaxAcceptance::Accepted);
                consumer.events
            })
            .expect("spawn 512 KiB stack thread");

        let actual = handle.join().expect("thread completes");
        let member_enters = actual
            .iter()
            .filter(|ev| matches!(ev, DeepWalkEvent::Enter(kind, _) if *kind == member_kind))
            .count();
        assert_eq!(member_enters, DEPTH);
        assert_eq!(actual, expected);
    });
    Ok("deep_walk_ok")
}

fn run_shared_import_prefix_dedup() -> Result<Value, Failure> {
    let long_module = format!("@org/{}/entry", "segment/".repeat(48_usize));
    let spec_count = 250_usize;
    let mut source = String::from("import defVal, { ");
    for idx in 0_usize..spec_count {
        if idx > 0_usize {
            source.push_str(", ");
        }
        write!(source, "sym{idx}").expect("write specifier");
    }
    writeln!(source, " }} from \"{long_module}\";").expect("write named import");
    writeln!(source, "import * as ns from \"{long_module}\";").expect("write ns import");
    source.push_str("sym0; sym125.child; sym249; defVal; ns.item;\n");

    let allocator = Allocator::new();
    let parsed = Parser::new(&allocator, &source, SourceType::ts())
        .with_options(schemas::parse_options())
        .parse();
    assert!(!parsed.panicked && parsed.diagnostics.is_empty());
    let table = imports::collect_imports(&parsed.program);
    assert_eq!(table.modules.len(), 1_usize);
    assert_eq!(table.modules[0].0, long_module.as_str());
    assert_eq!(table.entries.len(), spec_count + 2_usize);

    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = BytesAndFactQName { pairs: Vec::new() };
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("shared_imports.ts"),
        ByteSlice::from(source.as_bytes()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    let expected = vec![
        format!("{long_module}.sym0"),
        format!("{long_module}.sym125.child"),
        format!("{long_module}.sym125"),
        format!("{long_module}.sym249"),
        format!("{long_module}.default"),
        format!("{long_module}.item"),
        long_module,
    ];
    let from_fact: Vec<String> = consumer
        .pairs
        .iter()
        .map(|(fact_text, _)| fact_text.clone())
        .collect();
    let from_bytes: Vec<String> = consumer
        .pairs
        .iter()
        .map(|(_, bytes_text)| bytes_text.clone())
        .collect();
    assert_eq!(from_fact, expected);
    assert_eq!(from_bytes, expected);
    Ok("shared_prefix_ok")
}

/// Token-ownership, operator-parity, early-syntax, deep-walk, and qualified-name regression cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("token_ownership_and_contextual_bitset_invariants"),
        word: Word::Succeeds,
        input: || run_token_ownership_regressions,
        expect: Expect::Value("ownership_ok"),
    },
    Case {
        name: CaseName("parse_syntax_errors_rejected_without_eager_semantic"),
        word: Word::Succeeds,
        input: || run_parse_syntax_errors,
        expect: Expect::Value("parse_syntax_ok"),
    },
    Case {
        name: CaseName("qualified_name_resolves_imports_and_respects_shadowing"),
        word: Word::Succeeds,
        input: || run_qualified_name_imports,
        expect: Expect::Value("qname_ok"),
    },
    Case {
        name: CaseName("deep_member_chain_walks_iteratively_on_512kib_thread_stack"),
        word: Word::Succeeds,
        input: || run_deep_member_chain_512kib,
        expect: Expect::Value("deep_walk_ok"),
    },
    Case {
        name: CaseName("shared_import_prefix_deduplicates_module_and_matches_fact_bytes"),
        word: Word::Succeeds,
        input: || run_shared_import_prefix_dedup,
        expect: Expect::Value("shared_prefix_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
