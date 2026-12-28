//! Qualified-name and lexical-binding verification helpers for `ra_tree` tests.

use super::{FactCollector, NoopLexicalWalk, PointSpy, make_adapter, open};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, NodeLookup, SemanticEdge};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, SyntaxAcceptance, SyntaxProperty};

pub(super) fn verify_qualified_names() {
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
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut collector,
            &mut storage,
            "qname.rs",
            src.as_bytes(),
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
        tags: Vec::new(),
        fields: Vec::new(),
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
        tags: Vec::new(),
        fields: Vec::new(),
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

/// Consumer verifying lexical binding facts and O(1) `semantic_edge` behavior on Rust source.
struct BindingProbeConsumer {
    /// Captured `(node_span, target_span, ancestor_kinds)` for `Declaration` edges on `PathExpr`.
    decl_edges: Vec<(ByteSpan, ByteSpan, Vec<u16>)>,
    /// Captured `(node_span, target_span, ancestor_kinds)` for `Shadowed` edges on `IdentPat`.
    shadow_edges: Vec<(ByteSpan, ByteSpan, Vec<u16>)>,
    /// Captured `(span, reads, writes, access, state)` on `IdentPat` and `PathExpr` nodes.
    facts: Vec<(ByteSpan, SyntaxValue, SyntaxValue, SyntaxValue, SyntaxValue)>,
}

/// Bound walk for `BindingProbeConsumer`.
struct BindingProbeWalk<'a, T>(&'a mut BindingProbeConsumer, &'a T);

impl<'a, T> From<(&'a mut BindingProbeConsumer, &'a T)> for BindingProbeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BindingProbeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for BindingProbeConsumer {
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
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind.0 == path_expr_kind {
                let mut ancestors = vec![root];
                if let NodeLookup::Found(target) = self.1.semantic_edge_with_ancestors(
                    node,
                    SemanticEdge::Declaration,
                    &mut ancestors,
                ) {
                    assert!(ancestors.first().copied() == Some(root));
                    assert!(ancestors.get(1).copied() == Some(root));
                    let kinds = ancestors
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
                let mut ancestors = Vec::new();
                if let NodeLookup::Found(target) = self.1.semantic_edge_with_ancestors(
                    node,
                    SemanticEdge::Shadowed,
                    &mut ancestors,
                ) {
                    let kinds = ancestors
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
            children.clear();
            self.1.children(node, &mut children);
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

pub(super) fn verify_lexical_bindings() {
    verify_simple_binding_reads();
    verify_nested_shadowing();
}

fn verify_simple_binding_reads() {
    let spy = PointSpy::default();
    let adapter = make_adapter(spy.clone());
    let mut storage = adapter.storage();

    // 1. Simple declaration + read resolution and BindingReads = 1.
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
            src1.as_bytes(),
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
            .filter(|point| point.contains(".bindings"))
            .count(),
        1
    );
}

fn verify_nested_shadowing() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    // 2. Shadowing across nested blocks + root-to-parent ancestors on both Declaration & Shadowed.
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
            src2.as_bytes(),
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
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            for prop in PROPS {
                let owned = self.1.fact(node, prop)?;
                let borrowed = self.1.with_fact_bytes(node, prop, |bytes| {
                    std::str::from_utf8(bytes).expect("utf8").to_owned()
                })?;
                match (&owned, borrowed) {
                    (SyntaxValue::Text(expected), FactBytesMatch::Found(actual)) => {
                        assert_eq!(actual.as_str(), expected.as_str(), "mismatch for {prop:?}");
                        self.0.text_hits += 1;
                    }
                    (SyntaxValue::Text(expected), FactBytesMatch::Absent) => {
                        panic!("with_fact_bytes missed Text for {prop:?}: {expected:?}");
                    }
                    (_, FactBytesMatch::Found(actual)) => {
                        panic!(
                            "with_fact_bytes fabricated `{actual}` for non-Text {prop:?}: {owned:?}"
                        );
                    }
                    (_, FactBytesMatch::Absent) => {}
                }
                self.0.checked += 1;
            }
            kids.clear();
            self.1.children(node, &mut kids);
            for &child in kids.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

#[test]
fn with_fact_bytes_matches_fact_across_rust_properties() {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AncEvent {
    EnterAncestor(ryo_language::KindBits),
    Enter(ryo_language::KindBits),
    Leaf(ryo_language::KindBits),
    Leave,
}

struct AncestorsOnlyConsumer {
    visit_kind: ryo_language::KindBits,
    ancestor_kinds: Vec<ryo_language::KindBits>,
    events: Vec<AncEvent>,
}

struct AncestorsOnlyWalk<'a, T>(&'a mut AncestorsOnlyConsumer, &'a T);

impl<'a, T> From<(&'a mut AncestorsOnlyConsumer, &'a T)> for AncestorsOnlyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut AncestorsOnlyConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct AncVisitor<'a, Node> {
    visit_kind: ryo_language::KindBits,
    ancestor_kinds: &'a [ryo_language::KindBits],
    open: Vec<Node>,
    events: &'a mut Vec<AncEvent>,
}

impl<Node: Copy + Eq>
    ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort<Node>
    for AncVisitor<'_, Node>
{
    fn interest(
        &self,
        kind: ryo_language::KindBits,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::NodeInterest {
        use ryo_language::walk::concepts::syntax_tree::schema::NodeInterest;
        if kind == self.visit_kind {
            NodeInterest::Visit
        } else if self.ancestor_kinds.contains(&kind) {
            NodeInterest::AncestorsOnly
        } else {
            NodeInterest::DescendOnly
        }
    }

    fn structural_interest(
        &self,
        kind: ryo_language::KindBits,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::NodeInterest {
        <Self as ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort<
            Node,
        >>::interest(self, kind)
    }

    fn enter(
        &mut self,
        node: Node,
        facts: ryo_language::walk::concepts::syntax_tree::schema::NodeFacts,
    ) -> Result<ryo_language::walk::concepts::syntax_tree::schema::WalkDecision, WalkError> {
        self.open.push(node);
        self.events.push(AncEvent::Enter(facts.kind));
        Ok(ryo_language::walk::concepts::syntax_tree::schema::WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        node: Node,
        kind: ryo_language::KindBits,
    ) -> Result<ryo_language::walk::concepts::syntax_tree::schema::WalkDecision, WalkError> {
        self.open.push(node);
        self.events.push(AncEvent::EnterAncestor(kind));
        Ok(ryo_language::walk::concepts::syntax_tree::schema::WalkDecision::Descend)
    }

    fn leave(&mut self, node: Node) {
        let popped = self.open.pop();
        assert!(
            popped == Some(node),
            "leave must match exact entered handle"
        );
        self.events.push(AncEvent::Leave);
    }

    fn visit_leaf(
        &mut self,
        _: Node,
        facts: ryo_language::walk::concepts::syntax_tree::schema::NodeFacts,
    ) -> Result<(), WalkError> {
        self.events.push(AncEvent::Leaf(facts.kind));
        Ok(())
    }
}

impl TreeConsumerServicePort for AncestorsOnlyConsumer {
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
        use ryo_language::walk::concepts::syntax_tree::interface::PreorderWalkServicePort as _;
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

#[test]
fn ancestors_only_routes_to_enter_ancestor_with_exact_leave_pairing() {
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
            b"fn f() { let _ = 1 + 2; }\n",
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
