//! Round 3 adversarial regression tests for Python eager class-body qualification invalidation,
//! source-side equal-span semantic identity, cached wide child locate, and exact whitespace masks.

use super::super::factory;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK,
    KindMask, NodeList, NodeLookup, SemanticEdge, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance, SyntaxProperty};
use std::fmt::Write as _;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

fn open_tree<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

fn open_with<C>(consumer: &mut C, file: &str, source: &[u8]) -> Result<SyntaxAcceptance, WalkError>
where
    C: TreeConsumerServicePort,
{
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    open_tree(&adapter, consumer, &mut storage, file, source)
}

/// Filter controlling which `Name` nodes [`NameFactCollector`] records.
enum NameFilter {
    Any,
    Exact(&'static str),
}

/// Collect one property across `Name` nodes matching `filter` in preorder.
struct NameFactCollector {
    filter: NameFilter,
    property: SyntaxProperty,
    values: Vec<SyntaxValue>,
}

struct NameFactWalk<'a, T>(&'a mut NameFactCollector, &'a T);

impl<'a, T> From<(&'a mut NameFactCollector, &'a T)> for NameFactWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NameFactCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for NameFactCollector {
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
        = NameFactWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NameFactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == name_kind {
                let matches = match self.0.filter {
                    NameFilter::Any => true,
                    NameFilter::Exact(target) => {
                        self.1.fact(node, SyntaxProperty::StaticName)?
                            == SyntaxValue::Text(target.into())
                    }
                };
                if matches {
                    self.0.values.push(self.1.fact(node, self.0.property)?);
                }
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.0.iter().rev() {
                stack.push(ch);
            }
        }
        Ok(())
    }
}

struct EqualSpanConsumer {
    checked_fn: bool,
    checked_call: bool,
}
struct EqualSpanWalk<'a, T>(&'a mut EqualSpanConsumer, &'a T);

impl<'a, T> From<(&'a mut EqualSpanConsumer, &'a T)> for EqualSpanWalk<'a, T> {
    fn from((consumer, tree): (&'a mut EqualSpanConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for EqualSpanConsumer {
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
        = EqualSpanWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for EqualSpanWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let mod_kind = syntax_types::kind_bits(Kind::Node(Node::Module));
        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDef));
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        assert_eq!(self.1.node(root).kind, mod_kind);

        let mut ancs = NodeList(Vec::new());
        assert_eq!(
            self.1.has_semantic_edge(root, SemanticEdge::Declaration),
            Flag::Lowered,
            "ModModule must NEVER inherit equal-span StmtFunctionDef Declaration edge"
        );
        assert!(matches!(
            self.1
                .semantic_edge_with_ancestors(root, SemanticEdge::Declaration, &mut ancs),
            NodeLookup::Absent
        ));
        assert_eq!(
            self.1.has_semantic_edge(root, SemanticEdge::Shadowed),
            Flag::Lowered
        );
        assert_eq!(
            self.1.fact(root, SyntaxProperty::BindingKind)?,
            SyntaxValue::Absent
        );
        assert_eq!(
            self.1.fact(root, SyntaxProperty::BindingAccess)?,
            SyntaxValue::Absent
        );
        assert_eq!(
            self.1.fact(root, SyntaxProperty::BindingId)?,
            SyntaxValue::Absent
        );

        let mut stack = vec![root];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let kind = self.1.node(node).kind;
            if kind == fn_kind {
                assert_eq!(self.1.node(node).span, self.1.node(root).span);
                assert_eq!(
                    self.1.fact(node, SyntaxProperty::BindingKind)?,
                    SyntaxValue::Text("function".into())
                );
                assert_eq!(
                    self.1.fact(node, SyntaxProperty::BindingAccess)?,
                    SyntaxValue::BindingAccess(BindingAccess::Declaration)
                );
                self.0.checked_fn = true;
            } else if kind == name_kind {
                ancs.0.clear();
                let NodeLookup::Found(decl) =
                    self.1
                        .semantic_edge_with_ancestors(node, SemanticEdge::Declaration, &mut ancs)
                else {
                    panic!("expected recursive call f() to resolve to StmtFunctionDef");
                };
                assert_eq!(self.1.node(decl).kind, fn_kind);
                assert_eq!(ancs.0.len(), 1);
                assert_eq!(self.1.node(ancs.0[0]).kind, mod_kind);
                self.0.checked_call = true;
            } else {
                // Other AST nodes do not carry declaration assertions here.
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.0.iter().rev() {
                stack.push(ch);
            }
        }
        Ok(())
    }
}

struct BareExprConsumer(bool);
struct BareExprWalk<'a, T>(&'a mut BareExprConsumer, &'a T);

impl<'a, T> From<(&'a mut BareExprConsumer, &'a T)> for BareExprWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BareExprConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for BareExprConsumer {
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
        = BareExprWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BareExprWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let expr_kind = syntax_types::kind_bits(Kind::Node(Node::Expr));
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        assert_eq!(
            self.1.fact(root, SyntaxProperty::BindingAccess)?,
            SyntaxValue::Absent
        );
        let mut kids = NodeList(Vec::new());
        self.1.children(root, &mut kids);
        let stmt = kids.0[0];
        assert_eq!(self.1.node(stmt).kind, expr_kind);
        assert_eq!(
            self.1.fact(stmt, SyntaxProperty::BindingAccess)?,
            SyntaxValue::Absent
        );
        kids.0.clear();
        self.1.children(stmt, &mut kids);
        let name = kids.0[0];
        assert_eq!(self.1.node(name).kind, name_kind);
        assert_eq!(
            self.1.fact(name, SyntaxProperty::BindingAccess)?,
            SyntaxValue::BindingAccess(BindingAccess::Read)
        );
        self.0.0 = true;
        Ok(())
    }
}

struct WideLocateConsumer(usize);
struct WideLocateWalk<'a, T>(&'a mut WideLocateConsumer, &'a T);

impl<'a, T> From<(&'a mut WideLocateConsumer, &'a T)> for WideLocateWalk<'a, T> {
    fn from((consumer, tree): (&'a mut WideLocateConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for WideLocateConsumer {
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
        = WideLocateWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for WideLocateWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDef));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        let mut ancs = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == name_kind {
                ancs.0.clear();
                let NodeLookup::Found(decl) =
                    self.1
                        .semantic_edge_with_ancestors(node, SemanticEdge::Declaration, &mut ancs)
                else {
                    panic!("missing declaration in wide module");
                };
                assert_eq!(self.1.node(decl).kind, fn_kind);
                assert_eq!(ancs.0.len(), 1);
                self.0.0 += 1;
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.0.iter().rev() {
                stack.push(ch);
            }
        }
        Ok(())
    }
}

struct MaskConsumer {
    present: KindMask,
    adjacent: KindMask,
}
struct MaskWalk<'a, T>(&'a mut MaskConsumer, &'a T);

impl<'a, T> From<(&'a mut MaskConsumer, &'a T)> for MaskWalk<'a, T> {
    fn from((consumer, tree): (&'a mut MaskConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for MaskConsumer {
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
        = MaskWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for MaskWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut file_toks = SyntaxTokenList(Vec::new());
        self.1.file_tokens(TokenSelection::All, &mut file_toks);
        let mut actual = EMPTY_KIND_MASK;
        for tok in &file_toks.0 {
            actual.extend([tok.kind]);
        }
        let masks = self.1.token_kind_masks();
        let present = masks.present;
        assert_eq!(
            present, actual,
            "present_token_mask must match exact union of file_tokens(All)"
        );
        self.0.present = present;
        self.0.adjacent = masks.adjacent;
        Ok(())
    }
}

fn collect_name_facts(
    filter: NameFilter,
    property: SyntaxProperty,
    file: &str,
    source: &[u8],
) -> Vec<SyntaxValue> {
    let mut collector = NameFactCollector {
        filter,
        property,
        values: Vec::new(),
    };
    assert_eq!(
        open_with(&mut collector, file, source),
        Ok(SyntaxAcceptance::Accepted)
    );
    collector.values
}

fn collect_pi_qnames(file: &str, src: &str) -> Vec<SyntaxValue> {
    let prop = SyntaxProperty::QualifiedName;
    collect_name_facts(NameFilter::Exact("pi"), prop, file, src.as_bytes())
}

/// Verify R2-P0-17: eager class-body `global`/`nonlocal`, nested classes, branch merges,
/// and deferred function bodies.
pub(super) fn run_round3_eager_class_and_scope_invalidation() {
    let class_aug = concat!(
        "from math import pi\n",
        "class C:\n",
        "    global pi\n",
        "    pi += 1\n",
        "print(pi)\n",
    );
    assert_eq!(
        collect_pi_qnames("class_aug.py", class_aug),
        vec![SyntaxValue::Absent, SyntaxValue::Absent]
    );

    let class_assign = concat!(
        "from math import pi\n",
        "class C:\n",
        "    global pi\n",
        "    pi = 1\n",
        "print(pi)\n",
    );
    assert_eq!(
        collect_pi_qnames("class_assign.py", class_assign),
        vec![SyntaxValue::Absent, SyntaxValue::Absent]
    );

    let nested_class = concat!(
        "from math import pi\n",
        "class Outer:\n",
        "    class Inner:\n",
        "        global pi\n",
        "        pi += 1\n",
        "print(pi)\n",
    );
    assert_eq!(
        collect_pi_qnames("nested_class.py", nested_class),
        vec![SyntaxValue::Absent, SyntaxValue::Absent]
    );

    let nonlocal_class = concat!(
        "def outer():\n",
        "    from math import pi\n",
        "    class C:\n",
        "        nonlocal pi\n",
        "        pi += 1\n",
        "    return pi\n",
    );
    assert_eq!(
        collect_pi_qnames("nonlocal_class.py", nonlocal_class),
        vec![SyntaxValue::Absent, SyntaxValue::Absent]
    );

    let branch_class = concat!(
        "from math import pi\n",
        "if cond:\n",
        "    class C:\n",
        "        global pi\n",
        "        pi += 1\n",
        "print(pi)\n",
    );
    assert_eq!(
        collect_pi_qnames("branch_class.py", branch_class),
        vec![SyntaxValue::Absent, SyntaxValue::Absent]
    );

    let deferred_fn_with_class = concat!(
        "from math import pi\n",
        "def f():\n",
        "    global pi\n",
        "    class C:\n",
        "        global pi\n",
        "        pi += 1\n",
        "    return pi\n",
        "print(pi)\n",
    );
    assert_eq!(
        collect_pi_qnames("deferred_fn_class.py", deferred_fn_with_class),
        vec![
            SyntaxValue::Absent,
            SyntaxValue::Absent,
            SyntaxValue::Text("math.pi".into()),
        ]
    );

    let deferred_siblings = concat!(
        "from math import pi\n",
        "def f():\n",
        "    global pi\n",
        "    pi += 1\n",
        "    return pi\n",
        "def g():\n",
        "    return pi\n",
        "print(pi)\n",
    );
    assert_eq!(
        collect_pi_qnames("deferred_siblings.py", deferred_siblings),
        vec![
            SyntaxValue::Absent,
            SyntaxValue::Absent,
            SyntaxValue::Text("math.pi".into()),
            SyntaxValue::Text("math.pi".into()),
        ]
    );
}

/// Verify R2-P0-18: source-side semantic edges never collide across equal-span wrappers,
/// and wide-module locate uses cached children cleanly.
pub(super) fn run_round3_source_edge_identity_and_wide_locate() {
    let mut eq_consumer = EqualSpanConsumer {
        checked_fn: false,
        checked_call: false,
    };
    assert_eq!(
        open_with(&mut eq_consumer, "eq_no_nl.py", b"def f(): return f()"),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(eq_consumer.checked_fn && eq_consumer.checked_call);

    let mut bare_consumer = BareExprConsumer(false);
    assert_eq!(
        open_with(&mut bare_consumer, "bare.py", b"x"),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(bare_consumer.0);

    let mut wide = String::new();
    for idx in 0..300_usize {
        writeln!(wide, "def fn_{idx}(): return {idx}").expect("format fn");
    }
    for idx in 0..300_usize {
        writeln!(wide, "fn_{idx}()").expect("format call");
    }
    let mut wide_consumer = WideLocateConsumer(0);
    assert_eq!(
        open_with(&mut wide_consumer, "wide.py", wide.as_bytes()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(wide_consumer.0, 300);
}

/// Verify R2-P1-02: `Extra::Whitespace` presence and adjacency masks are exact (never copying presence into adjacency).
pub(super) fn run_round3_exact_whitespace_masks() {
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let str_bits = syntax_types::kind_bits(Kind::Token(Token::String));
    let nl_bits = syntax_types::kind_bits(Kind::Token(Token::Nl));
    // Every case verifies exact whitespace presence vs exact consecutive whitespace adjacency:
    // whitespace gaps are separated by real tokens, so `adjacent[Whitespace]` stays Lowered
    // even when `present[Whitespace]` is Raised.
    let cases: [(&str, &[u8], Flag, Flag); 8] = [
        ("tight.py", b"x=1", Flag::Lowered, Flag::Lowered),
        ("spaced.py", b"x = 1", Flag::Raised, Flag::Lowered),
        ("tight_nl.py", b"x=1\n", Flag::Lowered, Flag::Lowered),
        ("trailing_ws.py", b"x=1 \n", Flag::Raised, Flag::Lowered),
        ("tight_ann.py", b"x:\"int\"=1", Flag::Lowered, Flag::Lowered),
        (
            "spaced_ann.py",
            b"x:\"a + b\"=1",
            Flag::Raised,
            Flag::Lowered,
        ),
        ("multi_gap.py", b"x = 1 + 2 \n", Flag::Raised, Flag::Lowered),
        ("empty.py", b"", Flag::Lowered, Flag::Lowered),
    ];

    for (name, bytes, expect_present, expect_adjacent) in cases {
        let mut consumer = MaskConsumer {
            present: EMPTY_KIND_MASK,
            adjacent: EMPTY_KIND_MASK,
        };
        assert_eq!(
            open_with(&mut consumer, name, bytes),
            Ok(SyntaxAcceptance::Accepted)
        );
        assert_eq!(
            consumer.present[ws_bits], expect_present,
            "present_token_mask[Whitespace] mismatch for `{name}`"
        );
        assert_eq!(
            consumer.adjacent[ws_bits], expect_adjacent,
            "adjacent_token_mask[Whitespace] mismatch for `{name}`"
        );
    }

    // Genuine consecutive significant tokens (`"a" "b"`) and consecutive trivia (`\n\n\n`)
    // MUST still set `adjacent_token_mask`.
    let mut adj_consumer = MaskConsumer {
        present: EMPTY_KIND_MASK,
        adjacent: EMPTY_KIND_MASK,
    };
    assert_eq!(
        open_with(&mut adj_consumer, "adjacent.py", b"x = \"a\" \"b\"\n\n\n"),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(adj_consumer.present[ws_bits], Flag::Raised);
    assert_eq!(adj_consumer.adjacent[ws_bits], Flag::Lowered);
    assert_eq!(adj_consumer.adjacent[str_bits], Flag::Raised);
    assert_eq!(adj_consumer.adjacent[nl_bits], Flag::Raised);
}

struct RejectProbeConsumer {
    ast_walk_calls: usize,
    lexical_walk_calls: usize,
    comment_count: usize,
    comment_token_count: usize,
    diagnostics: Vec<ByteSpan>,
}

struct RejectProbeAstWalk<'a>(&'a mut RejectProbeConsumer);

impl<'a, T> From<(&'a mut RejectProbeConsumer, &'a T)> for RejectProbeAstWalk<'a> {
    fn from((consumer, _): (&'a mut RejectProbeConsumer, &'a T)) -> Self {
        Self(consumer)
    }
}

impl TreeWalkServicePort for RejectProbeAstWalk<'_> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.ast_walk_calls += 1_usize;
        Ok(())
    }
}

struct RejectProbeLexWalk<'a, L>(&'a mut RejectProbeConsumer, &'a L);

impl<'a, L> From<(&'a mut RejectProbeConsumer, &'a L)> for RejectProbeLexWalk<'a, L> {
    fn from((consumer, lexical): (&'a mut RejectProbeConsumer, &'a L)) -> Self {
        Self(consumer, lexical)
    }
}

impl TreeConsumerServicePort for RejectProbeConsumer {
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
        self.diagnostics.push(span);
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RejectProbeAstWalk<'a>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = RejectProbeLexWalk<'a, L>
    where
        Self: 'a;
}

impl<L: LexicalFileServicePort> TreeWalkServicePort for RejectProbeLexWalk<'_, L> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.comment_count = self.1.comments().len();
        let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
        let mut comment_mask = EMPTY_KIND_MASK;
        comment_mask.extend([comment_bits]);
        let mut toks = SyntaxTokenList(Vec::new());
        self.1
            .file_tokens(TokenSelection::Only(comment_mask), &mut toks);
        self.0.comment_token_count = toks.0.len();
        self.0.lexical_walk_calls += 1_usize;
        Ok(())
    }
}

fn new_reject_probe() -> RejectProbeConsumer {
    RejectProbeConsumer {
        ast_walk_calls: 0_usize,
        lexical_walk_calls: 0_usize,
        comment_count: 0_usize,
        comment_token_count: 0_usize,
        diagnostics: Vec::new(),
    }
}

#[test]
fn syntax_rejected_file_walks_lexical_file_service_without_fake_ast() {
    // R4.13: Syntax-rejected UTF-8 Python file emits syntax diagnostic, invokes LexicalWalk
    // (never AST Walk) with tokens + comments, and returns SyntaxAcceptance::Rejected.
    let mut consumer = new_reject_probe();
    assert_eq!(
        open_with(&mut consumer, "broken.py", b"if ( # noqa: PGH001\n"),
        Ok(SyntaxAcceptance::Rejected)
    );
    assert_eq!(consumer.ast_walk_calls, 0_usize);
    assert_eq!(consumer.lexical_walk_calls, 1_usize);
    assert_eq!(consumer.comment_count, 1_usize);
    assert_eq!(consumer.comment_token_count, 1_usize);
    assert_ne!(consumer.diagnostics.len(), 0_usize);

    // Invalid UTF-8 bytes remain strictly unwalked and Rejected.
    let mut bad_utf8 = new_reject_probe();
    assert_eq!(
        open_with(&mut bad_utf8, "bad_utf8.py", b"x = '\xff'\n"),
        Ok(SyntaxAcceptance::Rejected)
    );
    assert_eq!(bad_utf8.ast_walk_calls, 0_usize);
    assert_eq!(bad_utf8.lexical_walk_calls, 0_usize);
}

pub(super) fn run_round3_global_synthesis_and_except_handler_redef() {
    // 1. `global X` in a function synthesizes a module-scope variable binding (not ExternalGlobal/Unbound).
    let global_read = b"def f():\n    global X\n    print(X)\n";
    let read_kinds = collect_name_facts(
        NameFilter::Any,
        SyntaxProperty::BindingKind,
        "global_read.py",
        global_read,
    );
    assert_eq!(
        read_kinds,
        vec![SyntaxValue::Absent, SyntaxValue::Text("variable".into())],
        "print is builtin (Absent kind); X must resolve to synthesized module variable"
    );
    let read_states = collect_name_facts(
        NameFilter::Any,
        SyntaxProperty::BindingState,
        "global_read.py",
        global_read,
    );
    assert_eq!(
        read_states,
        vec![
            SyntaxValue::BindingState(BindingState::Builtin),
            SyntaxValue::BindingState(BindingState::UniqueDeclaration),
        ],
    );

    // 2. Nested function reading a name declared `global` in its enclosing function resolves to module variable.
    let nested_global = b"def f():\n    def g():\n        print(value)\n    global value\n";
    let nested_kinds = collect_name_facts(
        NameFilter::Any,
        SyntaxProperty::BindingKind,
        "nested_global.py",
        nested_global,
    );
    assert_eq!(
        nested_kinds,
        vec![SyntaxValue::Absent, SyntaxValue::Text("variable".into())],
    );

    // 3. `global value; del value` resolves deletion target to the synthesized module variable.
    let global_del = b"def f():\n    global value\n    del value\n";
    let del_kinds = collect_name_facts(
        NameFilter::Any,
        SyntaxProperty::BindingKind,
        "global_del.py",
        global_del,
    );
    assert_eq!(del_kinds, vec![SyntaxValue::Text("variable".into())]);

    // 4. `value = 1; global value` records 0 site reads on the pre-global assignment.
    let assign_before_global = b"def f():\n    value = 1\n    global value\n";
    let assign_reads = collect_name_facts(
        NameFilter::Any,
        SyntaxProperty::BindingReads,
        "assign_before_global.py",
        assign_before_global,
    );
    assert_eq!(assign_reads, vec![SyntaxValue::Number(0_i64.into())]);

    // 5. `except Exception as e:` must not alias reads/deletes of `e` back onto an earlier unused `e = 1`.
    for (file, src) in [
        (
            "handler_del.py",
            b"def f():\n    e = 1\n    try:\n        pass\n    except Exception as e:\n        del e\n"
                .as_slice(),
        ),
        (
            "handler_mod_read.py",
            b"e = 1\ntry:\n    pass\nexcept Exception as e:\n    print(e)\n".as_slice(),
        ),
    ] {
        let reads = collect_name_facts(NameFilter::Any, SyntaxProperty::BindingReads, file, src);
        assert_eq!(
            reads.first(),
            Some(&SyntaxValue::Number(0_i64.into())),
            "unused pre-try assignment `e = 1` in `{file}` must retain 0 reads"
        );
        let states = collect_name_facts(NameFilter::Any, SyntaxProperty::BindingState, file, src);
        assert_eq!(
            states.first(),
            Some(&SyntaxValue::BindingState(
                BindingState::AlternativeDeclarations
            )),
            "redefined `e = 1` in `{file}` must have alternative-declarations state"
        );
    }
}
