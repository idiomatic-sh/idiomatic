//! Qualified-name, lexical-binding, `with_fact_bytes`, and ancestor-routing tests for `ra_tree`.

use super::super::factory;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::connection::factory as connection_factory;
use crate::domain::fields::factory as fields_factory;
use crate::domain::labels::factory as labels_factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeList, NodeLookup, SemanticEdge, SyntaxFactBytesView, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Instruments, KindBits, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use std::sync::{Arc, Mutex};
use ryo_language::walk::concepts::lexical_scope::interface_test::{
    NoopLexicalScopeService, ScopedTestConsumer,
};
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_operators::lexical_scope::factory as lexical_scope_factory;

/// Build a production `ra_tree` adapter with real Rust field roles and supplied instruments.
fn make_adapter<I>(kit: I) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    let labels = labels_factory::new(kit.clone());
    let fields = fields_factory::new(kit.clone(), labels);
    let connection = connection_factory::new(kit.clone());
    factory::new(kit, fields, connection)
}

/// Recording instruments capturing point names visited during a file walk.
#[derive(Clone, Default)]
struct PointSpy {
    /// Recorded point names in order.
    points: Arc<Mutex<Vec<String>>>,
}

impl Instruments for PointSpy {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.points
            .lock()
            .expect("spy lock")
            .push(<&str>::from(point).to_owned());
    }

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

fn open<P, C>(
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
    let mut scoped = ScopedTestConsumer::from((consumer, lexical_scope_factory::new(QuietKit)));
    let mut session = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer: &mut scoped,
            storage,
        },
    ));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

/// Consumer evaluating a single requested property on every node of a chosen kind.
struct FactCollector {
    /// Target kind bits to query.
    target_kind: u16,
    /// Property to request on matching nodes.
    property: SyntaxProperty,
    /// Collected results in preorder.
    values: Vec<Result<SyntaxValue, WalkError>>,
}

struct FactWalk<'a, T>(&'a mut FactCollector, &'a T);

impl<'a, T> From<(&'a mut FactCollector, &'a T)> for FactWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FactCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FactCollector {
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
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind.0 == self.0.target_kind {
                self.0.values.push(self.1.fact(node, self.0.property));
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

/// Consumer verifying lexical binding facts and O(1) `semantic_edge` behavior on Rust source.
struct BindingProbeConsumer {
    /// Captured `(node_span, target_span, ancestor_kinds)` for `Declaration` edges on `PathExpr`.
    decl_edges: Vec<(ByteSpan, ByteSpan, Vec<u16>)>,
    /// Captured `(node_span, target_span, ancestor_kinds)` for `Shadowed` edges on `IdentPat`.
    shadow_edges: Vec<(ByteSpan, ByteSpan, Vec<u16>)>,
    /// Captured `(span, reads, writes, access, state)` on `IdentPat` and `PathExpr` nodes.
    facts: Vec<(ByteSpan, SyntaxValue, SyntaxValue, SyntaxValue, SyntaxValue)>,
}

struct BindingProbeWalk<'a, T>(&'a mut BindingProbeConsumer, &'a T);

impl<'a, T> From<(&'a mut BindingProbeConsumer, &'a T)> for BindingProbeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BindingProbeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for BindingProbeConsumer {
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
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = BindingProbeWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BindingProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let path_expr_kind = syntax_types::kind_bits(Kind::Node(Node::PathExpr)).0;
        let ident_pat_kind = syntax_types::kind_bits(Kind::Node(Node::IdentPat)).0;
        let root = self.1.root();
        let mut stack = vec![root];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind.0 == path_expr_kind {
                let mut ancestors = NodeList(vec![root]);
                if let NodeLookup::Found(target) = self.1.semantic_edge_with_ancestors(
                    node,
                    SemanticEdge::Declaration,
                    &mut ancestors,
                ) {
                    assert!(ancestors.0.first().copied() == Some(root));
                    assert!(ancestors.0.get(1).copied() == Some(root));
                    let kinds = ancestors
                        .0
                        .iter()
                        .skip(1)
                        .map(|&anc| self.1.node(anc).kind.0)
                        .collect();
                    self.0
                        .decl_edges
                        .push((info.span, self.1.node(target).span, kinds));
                }
                self.0.facts.push((
                    info.span,
                    self.1.fact(node, SyntaxProperty::BindingReads)?,
                    self.1.fact(node, SyntaxProperty::BindingWrites)?,
                    self.1.fact(node, SyntaxProperty::BindingAccess)?,
                    self.1.fact(node, SyntaxProperty::BindingState)?,
                ));
            } else if info.kind.0 == ident_pat_kind {
                let mut ancestors = NodeList(Vec::new());
                if let NodeLookup::Found(target) = self.1.semantic_edge_with_ancestors(
                    node,
                    SemanticEdge::Shadowed,
                    &mut ancestors,
                ) {
                    let kinds = ancestors
                        .0
                        .iter()
                        .map(|&anc| self.1.node(anc).kind.0)
                        .collect();
                    self.0
                        .shadow_edges
                        .push((info.span, self.1.node(target).span, kinds));
                }
                let scope_id = self.1.fact(node, SyntaxProperty::ScopeId)?;
                let binding_id = self.1.fact(node, SyntaxProperty::BindingId)?;
                let decls = self.1.fact(node, SyntaxProperty::BindingDeclaration)?;
                assert!(matches!(scope_id, SyntaxValue::Number(_)));
                assert!(matches!(binding_id, SyntaxValue::Number(_)));
                assert!(matches!(decls, SyntaxValue::Items(_)));
                self.0.facts.push((
                    info.span,
                    self.1.fact(node, SyntaxProperty::BindingReads)?,
                    self.1.fact(node, SyntaxProperty::BindingWrites)?,
                    self.1.fact(node, SyntaxProperty::BindingAccess)?,
                    self.1.fact(node, SyntaxProperty::BindingState)?,
                ));
            } else {
                // Other node kinds are traversed for descendants.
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

/// Differential consumer checking `fact()` vs `with_fact_bytes()` on every AST node & property.
#[derive(Default)]
struct DiffFactsConsumer {
    checked: usize,
    text_hits: usize,
}

struct DiffFactsWalk<'a, T>(&'a mut DiffFactsConsumer, &'a T);

impl<'a, T> From<(&'a mut DiffFactsConsumer, &'a T)> for DiffFactsWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DiffFactsConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DiffFactsConsumer {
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
        = DiffFactsWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DiffFactsWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        const PROPS: [SyntaxProperty; 9] = [
            SyntaxProperty::QualifiedName,
            SyntaxProperty::BindingKind,
            SyntaxProperty::NumericDigits,
            SyntaxProperty::NumericSuffix,
            SyntaxProperty::NumericOrder,
            SyntaxProperty::StringDecoded,
            SyntaxProperty::StringRaw,
            SyntaxProperty::DecorationTarget,
            SyntaxProperty::DecorationArguments,
        ];
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            for prop in PROPS {
                let owned = self.1.fact(node, prop)?;
                let borrowed = self.1.fact_bytes(node, prop)?;
                match (&owned, SyntaxFactBytesView::from(&borrowed)) {
                    (SyntaxValue::Text(expected), SyntaxFactBytesView::Bytes(actual_bytes)) => {
                        let actual =
                            std::str::from_utf8(<&[u8]>::from(actual_bytes)).expect("utf8");
                        assert_eq!(actual, expected.as_str(), "mismatch for {prop:?}");
                        self.0.text_hits += 1;
                    }
                    (SyntaxValue::Text(expected), SyntaxFactBytesView::Absent) => {
                        panic!("fact_bytes missed Text for {prop:?}: {expected:?}");
                    }
                    (_, SyntaxFactBytesView::Bytes(actual_bytes)) => {
                        let actual =
                            std::str::from_utf8(<&[u8]>::from(actual_bytes)).expect("utf8");
                        panic!("fact_bytes fabricated `{actual}` for non-Text {prop:?}: {owned:?}");
                    }
                    (_, SyntaxFactBytesView::Absent) => {}
                }
                self.0.checked += 1;
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &child in kids.0.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AncEvent {
    EnterAncestor(KindBits),
    Enter(KindBits),
    Leaf(KindBits),
    Leave,
}

struct AncestorsOnlyConsumer {
    visit_kind: KindBits,
    ancestor_kinds: Vec<KindBits>,
    events: Vec<AncEvent>,
}

struct AncestorsOnlyWalk<'a, T>(&'a mut AncestorsOnlyConsumer, &'a T);

impl<'a, T> From<(&'a mut AncestorsOnlyConsumer, &'a T)> for AncestorsOnlyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut AncestorsOnlyConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct AncVisitor<'a, Node> {
    visit_kind: KindBits,
    ancestor_kinds: &'a [KindBits],
    open: Vec<Node>,
    events: &'a mut Vec<AncEvent>,
}

impl<Node: Copy + Eq> PreorderVisitorServicePort<Node> for AncVisitor<'_, Node> {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if kind == self.visit_kind {
            NodeInterest::Visit
        } else if self.ancestor_kinds.contains(&kind) {
            NodeInterest::AncestorsOnly
        } else {
            NodeInterest::DescendOnly
        }
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        <Self as PreorderVisitorServicePort<Node>>::interest(self, kind)
    }

    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.open.push(node);
        self.events.push(AncEvent::Enter(facts.kind));
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, node: Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.open.push(node);
        self.events.push(AncEvent::EnterAncestor(kind));
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: Node) {
        let popped = self.open.pop();
        assert!(
            popped == Some(node),
            "leave must match exact entered handle"
        );
        self.events.push(AncEvent::Leave);
    }

    fn visit_leaf(&mut self, _: Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.events.push(AncEvent::Leaf(facts.kind));
        Ok(())
    }
}

impl TreeConsumerServicePort for AncestorsOnlyConsumer {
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
        = AncestorsOnlyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for AncestorsOnlyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = AncVisitor {
            visit_kind: self.0.visit_kind,
            ancestor_kinds: &self.0.ancestor_kinds,
            open: Vec::new(),
            events: &mut self.0.events,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        assert!(visitor.open.is_empty(), "all entered ancestors must leave");
        Ok(())
    }
}

fn verify_qualified_names() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = concat!(
        "use std::mem::{self, drop as d};\n",
        "use std::fmt::Debug as _;\n",
        "fn f() { d(1); mem::forget(2); std::mem::swap(); Debug; }\n",
        "fn g(d: i32) { d; fn inner() { d(0); } }\n",
        "fn same_frame_ns() { use std::mem as m; let m = String::new(); m::drop(m); }\n",
        "fn h() { let d = d; d; }\n",
        "fn cond(v: Option<i32>) { if let Some(d) = v { d; } else { d; } while let Some(mem) = v { mem::drop(mem); } }\n",
        "mod inner { use std::io::Read as d; fn k() { d; } }\n",
        "fn after_mod() { { use std::fs::File as d; d; } d; }\n",
    );
    let mut collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::PathExpr)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut collector,
            &mut storage,
            "qname.rs",
            src.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        collector.values,
        vec![
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("std::mem::forget".into())),
            Ok(SyntaxValue::Text("std::mem::swap".into())),
            Ok(SyntaxValue::Text("Debug".into())),
            Ok(SyntaxValue::Text("d".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("String::new".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("m".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("d".into())),
            Ok(SyntaxValue::Text("v".into())),
            Ok(SyntaxValue::Text("d".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("v".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("mem".into())),
            Ok(SyntaxValue::Text("std::io::Read".into())),
            Ok(SyntaxValue::Text("std::fs::File".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
        ]
    );
    let mut stmt_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::ExprStmt)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut stmt_collector,
            &mut storage,
            "stmt.rs",
            b"use std::mem::drop as d;\nfn f() { d; }\n",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(stmt_collector.values, vec![Ok(SyntaxValue::Absent)]);
    let mut type_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::PathType)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut type_collector,
            &mut storage,
            "type_ns.rs",
            b"use std::string::String as S;\nfn f() { let S = 1; let _: S = String::new(); let _ = S; }\n",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        type_collector.values,
        vec![Ok(SyntaxValue::Text("std::string::String".into()))]
    );
}

fn verify_simple_binding_reads() {
    let spy = PointSpy::default();
    let adapter = make_adapter(spy.clone());
    let mut storage = adapter.storage();
    let src1 = "fn f() { let x = 1; let y = x + 1; }\n";
    let mut probe1 = BindingProbeConsumer {
        decl_edges: Vec::new(),
        shadow_edges: Vec::new(),
        facts: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut probe1,
            &mut storage,
            "reads.rs",
            src1.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let x_decl = src1.find("x = 1").expect("x decl");
    let x_read = src1.find("x + 1").expect("x read");
    assert_eq!(probe1.decl_edges.len(), 1);
    assert_eq!(
        u32::from(probe1.decl_edges[0].0.start),
        u32::try_from(x_read).expect("u32")
    );
    assert_eq!(
        u32::from(probe1.decl_edges[0].1.start),
        u32::try_from(x_decl).expect("u32")
    );
    assert_eq!(probe1.shadow_edges.len(), 0);
    let x_read_fact = probe1
        .facts
        .iter()
        .find(|(span, ..)| u32::from(span.start) == u32::try_from(x_read).expect("u32"))
        .expect("x read fact");
    assert_eq!(x_read_fact.1, SyntaxValue::Number(1_i64.into()));
    assert_eq!(x_read_fact.2, SyntaxValue::Number(0_i64.into()));
    assert_eq!(
        x_read_fact.3,
        SyntaxValue::BindingAccess(BindingAccess::Read)
    );
    assert_eq!(
        x_read_fact.4,
        SyntaxValue::BindingState(BindingState::UniqueDeclaration)
    );
    assert_eq!(
        spy.points
            .lock()
            .expect("spy lock")
            .iter()
            .filter(|p| p.contains(".bindings"))
            .count(),
        1
    );
}

fn verify_nested_shadowing() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src2 = "fn g() { let x = 1; { let x = 2; x }; }\n";
    let mut probe2 = BindingProbeConsumer {
        decl_edges: Vec::new(),
        shadow_edges: Vec::new(),
        facts: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut probe2,
            &mut storage,
            "shadow.rs",
            src2.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let outer_x = src2.find("x = 1").expect("outer x");
    let inner_x = src2.find("x = 2").expect("inner x");
    let inner_read = src2.rfind('x').expect("inner read");
    assert_eq!(probe2.shadow_edges.len(), 1);
    assert_eq!(
        u32::from(probe2.shadow_edges[0].0.start),
        u32::try_from(inner_x).expect("u32")
    );
    assert_eq!(
        u32::from(probe2.shadow_edges[0].1.start),
        u32::try_from(outer_x).expect("u32")
    );
    let root_bits = syntax_types::kind_bits(Kind::Node(Node::SourceFile)).0;
    let let_bits = syntax_types::kind_bits(Kind::Node(Node::LetStmt)).0;
    assert_eq!(probe2.shadow_edges[0].2.first().copied(), Some(root_bits));
    assert_eq!(probe2.shadow_edges[0].2.last().copied(), Some(let_bits));
    assert_eq!(probe2.decl_edges.len(), 1);
    assert_eq!(
        u32::from(probe2.decl_edges[0].0.start),
        u32::try_from(inner_read).expect("u32")
    );
    assert_eq!(
        u32::from(probe2.decl_edges[0].1.start),
        u32::try_from(inner_x).expect("u32")
    );
    assert_eq!(probe2.decl_edges[0].2.first().copied(), Some(root_bits));
    assert_eq!(probe2.decl_edges[0].2.last().copied(), Some(let_bits));
    assert!(probe2.decl_edges[0].2.len() > probe2.shadow_edges[0].2.len());
}

fn verify_type_anchored_path_does_not_read_local() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let src_unused = "fn f(default: u8) -> u8 { <u8 as Default>::default() }\n";
    let mut probe_unused = BindingProbeConsumer {
        decl_edges: Vec::new(),
        shadow_edges: Vec::new(),
        facts: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut probe_unused,
            &mut storage,
            "type_anchor_unused.rs",
            src_unused.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(
        probe_unused.decl_edges.is_empty(),
        "<u8 as Default>::default() must not record a lexical read of param `default`"
    );
    let param_pos = src_unused.find("default: u8").expect("param decl");
    let param_fact = probe_unused
        .facts
        .iter()
        .find(|(span, ..)| u32::from(span.start) == u32::try_from(param_pos).expect("u32"))
        .expect("param binding fact");
    assert_eq!(param_fact.1, SyntaxValue::Number(0_i64.into()));

    let src_mixed = "fn g(default: u8) -> u8 { let _ = <u8 as Default>::default(); default }\n";
    let mut probe_mixed = BindingProbeConsumer {
        decl_edges: Vec::new(),
        shadow_edges: Vec::new(),
        facts: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut probe_mixed,
            &mut storage,
            "type_anchor_mixed.rs",
            src_mixed.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let mixed_param = src_mixed.find("default: u8").expect("mixed param");
    let trailing_read = src_mixed.rfind("default").expect("trailing read");
    assert_eq!(probe_mixed.decl_edges.len(), 1);
    assert_eq!(
        u32::from(probe_mixed.decl_edges[0].0.start),
        u32::try_from(trailing_read).expect("u32")
    );
    assert_eq!(
        u32::from(probe_mixed.decl_edges[0].1.start),
        u32::try_from(mixed_param).expect("u32")
    );
}

fn verify_with_fact_bytes() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = concat!(
        "use std::mem::drop as d;\n",
        "#[allow(dead_code)]\n",
        "fn f() {\n",
        "    let a = 0x1f32;\n",
        "    let b = 0x1_u32;\n",
        "    let c = 0b1010_u8;\n",
        "    let d_num = 1.5e-2f32;\n",
        "    let e_num = 2.0e3;\n",
        "    let s1 = \"plain\";\n",
        "    let s2 = \"a\\nb\";\n",
        "    let s3 = r#\"raw\"#;\n",
        "    let s4 = \"cr\\r\\nlf\";\n",
        "    d(a);\n",
        "}\n",
    );
    let mut consumer = DiffFactsConsumer::default();
    assert_eq!(
        open(
            &adapter,
            &mut consumer,
            &mut storage,
            "diff.rs",
            src.as_bytes()
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(consumer.checked > 100);
    assert!(consumer.text_hits >= 15);
}

fn verify_ancestors_only() {
    let root_kind = syntax_types::kind_bits(Kind::Node(Node::SourceFile));
    let fn_kind = syntax_types::kind_bits(Kind::Node(Node::Fn));
    let bin_kind = syntax_types::kind_bits(Kind::Node(Node::BinExpr));
    let lit_kind = syntax_types::kind_bits(Kind::Node(Node::Literal));
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = AncestorsOnlyConsumer {
        visit_kind: lit_kind,
        ancestor_kinds: vec![root_kind, fn_kind, bin_kind],
        events: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut consumer,
            &mut storage,
            "anc.rs",
            b"fn f() { let _ = 1 + 2; }\n"
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        consumer.events,
        vec![
            AncEvent::EnterAncestor(root_kind),
            AncEvent::EnterAncestor(fn_kind),
            AncEvent::EnterAncestor(bin_kind),
            AncEvent::Leaf(lit_kind),
            AncEvent::Leaf(lit_kind),
            AncEvent::Leave,
            AncEvent::Leave,
            AncEvent::Leave,
        ]
    );
}

/// Scenarios exercised on Rust semantic passes and preorder routing.
#[derive(Clone, Copy)]
enum Scenario {
    /// `QualifiedName` resolves aliases, scoping, discard, and shadowing.
    QualifiedNames,
    /// Lexical bindings resolve declarations, reads, writes, shadowing, and ancestors.
    LexicalBindings,
    /// `with_fact_bytes` matches `fact` across all text properties.
    WithFactBytesParity,
    /// `AncestorsOnly` routes to `enter_ancestor` with exact `leave` pairing.
    AncestorsOnlyRouting,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("qualified_name_resolves_rust_use_aliases_scoping_discard_and_shadowing"),
        word: Word::Succeeds,
        input: || Scenario::QualifiedNames,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName(
            "lexical_bindings_resolve_declarations_reads_writes_shadowing_and_ancestors",
        ),
        word: Word::Succeeds,
        input: || Scenario::LexicalBindings,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("with_fact_bytes_matches_fact_across_rust_properties"),
        word: Word::Succeeds,
        input: || Scenario::WithFactBytesParity,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("ancestors_only_routes_to_enter_ancestor_with_exact_leave_pairing"),
        word: Word::Succeeds,
        input: || Scenario::AncestorsOnlyRouting,
        expect: Expect::Value("ok"),
    },
];

fn subject(given: Input) -> Value {
    match given {
        Scenario::QualifiedNames => verify_qualified_names(),
        Scenario::LexicalBindings => {
            verify_simple_binding_reads();
            verify_nested_shadowing();
            verify_type_anchored_path_does_not_read_local();
        }
        Scenario::WithFactBytesParity => verify_with_fact_bytes(),
        Scenario::AncestorsOnlyRouting => verify_ancestors_only(),
    }
    "ok"
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
