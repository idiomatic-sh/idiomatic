//! Round 2 adversarial regression tests for `oxc_tree` declarations, tokens, array holes, dormancy, and traversal.

use super::super::factory as oxc_tree_factory;
use super::adapter_probe_test::{self, NoopLex, PointRecorder, UnitDecoder};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, OperatorTag,
    SemanticEdge,
    SyntaxTokenList, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty,
};
use std::fmt::Write as _;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

/// Consumer verifying rest/catch/wide-module `semantic_edge` resolution and ancestor chains.
struct DeclResolveConsumer {
    targets: Vec<(String, KindBits, usize)>,
}

struct DeclResolveWalk<'a, T>(&'a mut DeclResolveConsumer, &'a T);

impl<'a, T> From<(&'a mut DeclResolveConsumer, &'a T)> for DeclResolveWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DeclResolveConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DeclResolveConsumer {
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
        = DeclResolveWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeclResolveWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let read_val = SyntaxValue::BindingAccess(BindingAccess::Read);
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind != ident_kind {
                continue;
            }
            if self.1.fact(node, SyntaxProperty::BindingAccess)? != read_val {
                continue;
            }
            let SyntaxValue::Text(name) = self.1.fact(node, SyntaxProperty::StaticName)? else {
                continue;
            };
            if name.as_str() == "use" {
                continue;
            }
            assert_eq!(
                self.1.has_semantic_edge(node, SemanticEdge::Declaration),
                Flag::Raised
            );
            let mut ancs = NodeList(Vec::new());
            let NodeLookup::Found(decl) =
                self.1
                    .semantic_edge_with_ancestors(node, SemanticEdge::Declaration, &mut ancs)
            else {
                panic!("missing declaration for read of `{name}`");
            };
            assert!(ancs.0.first().copied() == Some(self.1.root()));
            self.0
                .targets
                .push((name.to_string(), self.1.node(decl).kind, ancs.0.len()));
        }
        Ok(())
    }
}

/// Consumer checking selection-independent token ownership and exact per-file token presence mask.
struct TokenInvariantConsumer {
    nodes_checked: usize,
    mask: KindMask,
}

impl Default for TokenInvariantConsumer {
    fn default() -> Self {
        Self {
            nodes_checked: 0,
            mask: EMPTY_KIND_MASK,
        }
    }
}

struct TokenInvariantWalk<'a, T>(&'a mut TokenInvariantConsumer, &'a T);

impl<'a, T> From<(&'a mut TokenInvariantConsumer, &'a T)> for TokenInvariantWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TokenInvariantConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TokenInvariantConsumer {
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
        = TokenInvariantWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TokenInvariantWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ident_tok = syntax_types::kind_bits(Kind::Token(Token::Identifier));
        let mut ident_mask = EMPTY_KIND_MASK;
        ident_mask.extend([ident_tok]);
        let mut actual_kinds = EMPTY_KIND_MASK;
        let mut all_toks = SyntaxTokenList(Vec::new());
        let mut only_ident = SyntaxTokenList(Vec::new());
        for (node, _) in adapter_probe_test::collect_nodes(self.1) {
            all_toks.0.clear();
            only_ident.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut all_toks);
            self.1
                .tokens(node, TokenSelection::Only(ident_mask), &mut only_ident);
            let filtered: Vec<_> = all_toks
                .0
                .iter()
                .copied()
                .filter(|tok| tok.kind == ident_tok)
                .collect();
            assert_eq!(
                only_ident.0, filtered,
                "identifier-only token selection must agree identically with TokenSelection::All"
            );
            for tok in &all_toks.0 {
                actual_kinds.extend([tok.kind]);
            }
            self.0.nodes_checked += 1;
        }
        let reported = self.1.token_kind_masks().present;
        assert_eq!(
            reported, actual_kinds,
            "present_token_mask must match the exact union of emitted tokens"
        );
        self.0.mask = reported;
        Ok(())
    }
}

/// Consumer comparing `ExpressionKey` on every `ArrayExpression` in a file.
#[derive(Default)]
struct ArrayKeyConsumer {
    keys: Vec<SyntaxValue>,
}

struct ArrayKeyWalk<'a, T>(&'a mut ArrayKeyConsumer, &'a T);

impl<'a, T> From<(&'a mut ArrayKeyConsumer, &'a T)> for ArrayKeyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ArrayKeyConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ArrayKeyConsumer {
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
        = ArrayKeyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ArrayKeyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let arr_kind = syntax_types::kind_bits(Kind::Node(Node::ArrayExpression));
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind == arr_kind {
                self.0
                    .keys
                    .push(self.1.fact(node, SyntaxProperty::ExpressionKey)?);
            }
        }
        Ok(())
    }
}

/// Consumer checking `Preorder` walk produces the exact same node sequence as recursive `children()`.
#[derive(Default)]
struct PreorderOracleConsumer {
    visited: usize,
}

struct PreorderOracleWalk<'a, T>(&'a mut PreorderOracleConsumer, &'a T);

impl<'a, T> From<(&'a mut PreorderOracleConsumer, &'a T)> for PreorderOracleWalk<'a, T> {
    fn from((consumer, tree): (&'a mut PreorderOracleConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for PreorderOracleConsumer {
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
        = PreorderOracleWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

struct SeqRecorder(Vec<(KindBits, FieldCode, ByteSpan, OperatorTag)>);

impl<N> PreorderVisitorServicePort<N> for SeqRecorder
where
    N: Copy + Eq,
{
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, _node: N, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.0
            .push((facts.kind, facts.field, facts.span, facts.tag));
        Ok(WalkDecision::Descend)
    }

    fn visit_leaf(&mut self, _node: N, facts: NodeFacts) -> Result<(), WalkError> {
        self.0
            .push((facts.kind, facts.field, facts.span, facts.tag));
        Ok(())
    }

    fn enter_ancestor(&mut self, _node: N, _kind: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: N) {}
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for PreorderOracleWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let from_children: Vec<_> = adapter_probe_test::collect_nodes(self.1)
            .into_iter()
            .map(|(_, facts)| (facts.kind, facts.field, facts.span, facts.tag))
            .collect();
        let mut recorder = SeqRecorder(Vec::new());
        T::Preorder::from((self.1, &mut recorder)).run()?;
        assert_eq!(
            recorder.0, from_children,
            "direct preorder walk must match recursive children() identically"
        );
        self.0.visited = from_children.len();
        Ok(())
    }
}

/// Verify R2-P0-19 rest/catch declarations and R2-P1-03 wide-module cached lookups.
fn check_rest_catch_and_wide_module() -> Result<(), Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    let decl_src = b"function f(...xs) { return xs; }\nfunction g(...ys: number[]) { return ys; }\ntry {} catch (e) { use(e); }\ntry {} catch (err: unknown) { use(err); }\n";
    let mut decl_consumer = DeclResolveConsumer {
        targets: Vec::new(),
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut decl_consumer,
            &mut storage,
            NameText::from("decls.ts"),
            ByteSlice::from(decl_src.as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    let rest_kind = syntax_types::kind_bits(Kind::Node(Node::RestElement));
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
    assert_eq!(decl_consumer.targets.len(), 4);
    assert_eq!(decl_consumer.targets[0].0, "xs");
    assert_eq!(decl_consumer.targets[0].1, rest_kind);
    assert_eq!(decl_consumer.targets[1].0, "ys");
    assert_eq!(decl_consumer.targets[1].1, rest_kind);
    assert_eq!(decl_consumer.targets[2].0, "e");
    assert_eq!(decl_consumer.targets[2].1, ident_kind);
    assert_eq!(decl_consumer.targets[3].0, "err");
    assert_eq!(decl_consumer.targets[3].1, ident_kind);

    let mut wide = String::new();
    for idx in 0..300_usize {
        writeln!(wide, "const v{idx} = {idx};").expect("format decl");
    }
    for idx in 0..300_usize {
        writeln!(wide, "use(v{idx});").expect("format call");
    }
    let mut wide_consumer = DeclResolveConsumer {
        targets: Vec::new(),
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut wide_consumer,
            &mut storage,
            NameText::from("wide.ts"),
            ByteSlice::from(wide.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(wide_consumer.targets.len(), 300);
    Ok(())
}

/// Verify R2-P0-19 (selection-independent tokens, array holes) and R2-P1-02 (exact token presence mask).
fn run_round2_declarations_tokens_and_holes() -> Result<Value, Failure> {
    check_rest_catch_and_wide_module()?;
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    let tok_files: [(&str, &[u8]); 4] = [
        (
            "rest.ts",
            b"function f(...xs: number[]) { let N\\u0061N: number = 1; return xs; }\n",
        ),
        ("tight.ts", b"let x=1;"),
        (
            "comp.tsx",
            b"export const C = ({ a }: { a: string }) => <div title=\"hi\">hello</div>;\n",
        ),
        ("plain.js", b"const arr = [1, 2, null, true];\n"),
    ];
    for (name, bytes) in tok_files {
        let mut tok_consumer = TokenInvariantConsumer::default();
        assert_eq!(
            adapter_probe_test::open_outbound(
                &adapter,
                &mut tok_consumer,
                &mut storage,
                NameText::from(name),
                ByteSlice::from(bytes),
            )?,
            SyntaxAcceptance::Accepted
        );
        assert!(tok_consumer.nodes_checked > 0);
        if name == "tight.ts" {
            for absent in [
                Kind::Token(Token::Null),
                Kind::Token(Token::Boolean),
                Kind::Token(Token::JsxText),
                Kind::Extra(Extra::Error),
            ] {
                assert_eq!(
                    tok_consumer.mask[syntax_types::kind_bits(absent)],
                    Flag::Lowered
                );
            }
        }
    }

    let hole_src = b"const a = [, 1];\nconst b = [1];\nconst c = [1, , 2];\nconst d = [1, 2];\nconst e = [1,];\nconst f = [1, ,];\n";
    let mut key_consumer = ArrayKeyConsumer::default();
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut key_consumer,
            &mut storage,
            NameText::from("holes.ts"),
            ByteSlice::from(hole_src.as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(key_consumer.keys.len(), 6);
    assert_ne!(
        key_consumer.keys[0], key_consumer.keys[1],
        "[, 1] must differ from [1]"
    );
    assert_ne!(
        key_consumer.keys[2], key_consumer.keys[3],
        "[1, , 2] must differ from [1, 2]"
    );
    assert_eq!(
        key_consumer.keys[1], key_consumer.keys[4],
        "[1] must equal [1,]"
    );
    assert_ne!(
        key_consumer.keys[1], key_consumer.keys[5],
        "[1] must differ from [1, ,]"
    );

    Ok("round2_ok")
}

/// Verify R2-P1-07 semantic/CFG dormancy and JS/JSX/TS/TSX preorder equivalence.
fn run_round2_dormancy_and_preorder_matrix() -> Result<Value, Failure> {
    let recorder = PointRecorder::default();
    let adapter = oxc_tree_factory::new(recorder.clone(), UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = PreorderOracleConsumer::default();
    let src = b"export function compute(x: number): number { return x > 0 ? x : -x; }\n";
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("dormant_active_flow.ts"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.visited > 5);
    let points = recorder.0.lock().expect("lock recorder");
    assert!(
        !points
            .iter()
            .any(|point| matches!(point.rsplit('.').next(), Some("semantic" | "cfg" | "flow"))),
        "semantic and CFG must remain strictly dormant when unqueried: {points:?}"
    );
    drop(points);

    let matrix: [(&str, &[u8]); 4] = [
        ("a.js", b"export function f(...xs) { try { return xs.map((v) => v + 1); } catch (e) { return [e]; } }\n"),
        ("b.jsx", b"export const App = ({ name }) => <section data-id=\"1\"><span>{name}</span></section>;\n"),
        ("c.ts", b"interface I<T> { m(a: T, ...rest: T[]): T; }\nclass C implements I<number> { constructor(public readonly x = 1) {} m(a: number, ...r: number[]) { return a + r.length; } }\n"),
        ("d.tsx", b"export function View<T extends string>(props: { label: T }) { return <><p>{props.label}</p></>; }\n"),
    ];
    let quiet_adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut quiet_storage = quiet_adapter.storage();
    for (file, bytes) in matrix {
        let mut oracle = PreorderOracleConsumer::default();
        assert_eq!(
            adapter_probe_test::open_outbound(
                &quiet_adapter,
                &mut oracle,
                &mut quiet_storage,
                NameText::from(file),
                ByteSlice::from(bytes),
            )?,
            SyntaxAcceptance::Accepted
        );
        assert!(oracle.visited > 5);
    }
    Ok("matrix_ok")
}

struct StructuralOnlyConsumer {
    hot1: Vec<KindBits>,
    cold: Vec<KindBits>,
    hot2: Vec<KindBits>,
}

struct StructuralOnlyWalk<'a, T>(&'a mut StructuralOnlyConsumer, &'a T);

impl<'a, T> From<(&'a mut StructuralOnlyConsumer, &'a T)> for StructuralOnlyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut StructuralOnlyConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for StructuralOnlyConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = StructuralOnlyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

struct StructuralOnlyVisitor<'a> {
    func_kind: KindBits,
    call_kind: KindBits,
    descend_kinds: [KindBits; 3],
    hot1_span: ByteSpan,
    cold_span: ByteSpan,
    hot2_span: ByteSpan,
    out: &'a mut StructuralOnlyConsumer,
}

impl StructuralOnlyVisitor<'_> {
    fn record(&mut self, facts: NodeFacts) {
        if facts.span.start >= self.hot1_span.start && facts.span.end <= self.hot1_span.end {
            self.out.hot1.push(facts.kind);
        } else if facts.span.start >= self.cold_span.start && facts.span.end <= self.cold_span.end {
            self.out.cold.push(facts.kind);
        } else if facts.span.start >= self.hot2_span.start && facts.span.end <= self.hot2_span.end {
            self.out.hot2.push(facts.kind);
        } else {
            // Outside the three function subtrees (for example the root Program node).
        }
    }
}

impl<N: Copy + Eq> PreorderVisitorServicePort<N> for StructuralOnlyVisitor<'_> {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        if kind == self.call_kind {
            NodeInterest::Visit
        } else if kind == self.func_kind || self.descend_kinds.contains(&kind) {
            NodeInterest::DescendOnly
        } else {
            NodeInterest::SkipSubtree
        }
    }

    fn enter(&mut self, _: N, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.record(facts);
        if facts.kind == self.func_kind && facts.span == self.cold_span {
            Ok(WalkDecision::DescendStructuralOnly)
        } else {
            Ok(WalkDecision::Descend)
        }
    }

    fn enter_ancestor(&mut self, _: N, _: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: N) {}

    fn visit_leaf(&mut self, _: N, facts: NodeFacts) -> Result<(), WalkError> {
        self.record(facts);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for StructuralOnlyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut kids = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut kids);
        assert_eq!(kids.0.len(), 3, "expected 3 top-level functions");
        let mut visitor = StructuralOnlyVisitor {
            func_kind: syntax_types::kind_bits(Kind::Node(Node::FunctionDeclaration)),
            call_kind: syntax_types::kind_bits(Kind::Node(Node::CallExpression)),
            descend_kinds: [
                syntax_types::kind_bits(Kind::Node(Node::BlockStatement)),
                syntax_types::kind_bits(Kind::Node(Node::VariableDeclaration)),
                syntax_types::kind_bits(Kind::Node(Node::VariableDeclarator)),
            ],
            hot1_span: self.1.node(kids.0[0]).span,
            cold_span: self.1.node(kids.0[1]).span,
            hot2_span: self.1.node(kids.0[2]).span,
            out: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

fn run_descend_structural_only() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let src = concat!(
        "function hot1() { const x = 1 + 2; }\n",
        "function cold() { const y = f(a, b); }\n",
        "function hot2() { const z = 3 + 4; }\n",
    );
    let mut consumer = StructuralOnlyConsumer {
        hot1: Vec::new(),
        cold: Vec::new(),
        hot2: Vec::new(),
    };
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("structural_only.ts"),
        ByteSlice::from(src.as_bytes()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);

    let func_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDeclaration));
    let call_kind = syntax_types::kind_bits(Kind::Node(Node::CallExpression));
    let bin_kind = syntax_types::kind_bits(Kind::Node(Node::BinaryExpression));
    let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));

    assert!(
        consumer.hot1.contains(&bin_kind),
        "hot1 must use active_table and visit BinaryExpression"
    );
    assert_eq!(
        consumer.cold,
        vec![func_kind, call_kind],
        "cold subtree must prune BlockStatement/VariableDeclaration/Identifier via structural_table and visit only FunctionDeclaration + CallExpression"
    );
    assert!(
        !consumer.cold.contains(&ident_kind),
        "cold subtree must skip Identifier nodes"
    );
    assert!(
        consumer.hot2.contains(&bin_kind),
        "hot2 after cold must restore active_table and visit BinaryExpression"
    );
    Ok("structural_ok")
}

/// Round 2 declaration, token, dormancy, and preorder traversal regression cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("round2_declarations_tokens_holes_and_wide_module"),
        word: Word::Succeeds,
        input: || run_round2_declarations_tokens_and_holes,
        expect: Expect::Value("round2_ok"),
    },
    Case {
        name: CaseName("round2_dormancy_and_preorder_matrix"),
        word: Word::Succeeds,
        input: || run_round2_dormancy_and_preorder_matrix,
        expect: Expect::Value("matrix_ok"),
    },
    Case {
        name: CaseName("descend_structural_only_prunes_cold_subtree_and_restores_active_table"),
        word: Word::Succeeds,
        input: || run_descend_structural_only,
        expect: Expect::Value("structural_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
