//! Deep-chain stack-safety and preorder equivalence tests for `ruff_tree::passes::walk`.

use super::super::factory;
use super::super::schemas;
use super::super::types::{AnnotationOrigin, ParentNode, PyInterestTable, PyNode, StringContext};
use super::dismantle::StringAnnotations;
use super::walk::{PreorderTraversal, WalkStep};
use super::{annotations, children};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ruff_python_ast::{AnyNodeRef, Mod};
use ruff_python_parser::{Mode, ParseOptions};
use ruff_text_size::Ranged;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeList, SyntaxFactBytesView, SyntaxTokenList, TokenSelection,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, MeasurementCount, NameText, Offset,
    OutcomeName, PointName, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::{Arc, Mutex};
use std::thread::Builder;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

fn run_walk<'ast, V: PreorderVisitorServicePort<PyNode<'ast>>>(
    root: PyNode<'ast>,
    source_len: Offset,
    annotations: &'ast StringAnnotations,
    active_table: &PyInterestTable,
    structural_table: &PyInterestTable,
    visitor: &mut V,
) -> Result<(), WalkError> {
    let mut traversal = PreorderTraversal::new(
        root,
        source_len,
        annotations,
        active_table,
        structural_table,
    );
    loop {
        match traversal.next_step() {
            WalkStep::Done => break,
            WalkStep::Leave(node) => visitor.leave(node),
            WalkStep::VisitLeaf { node, facts } => visitor.visit_leaf(node, facts)?,
            WalkStep::EnterAncestor { node, kind } => {
                let decision = visitor.enter_ancestor(node, kind)?;
                traversal.descend(node, decision);
            }
            WalkStep::EnterBranch { node, facts } => {
                let decision = visitor.enter(node, facts)?;
                traversal.descend(node, decision);
            }
        }
    }
    Ok(())
}

fn table_from_fn(mut interest: impl FnMut(KindBits) -> NodeInterest) -> PyInterestTable {
    let mut table = [NodeInterest::Visit; 256];
    for (raw, slot) in table.iter_mut().enumerate() {
        *slot = interest(KindBits(u16::try_from(raw).unwrap_or(u16::MAX)));
    }
    PyInterestTable(table)
}

fn table_get(table: &PyInterestTable, kind: KindBits) -> NodeInterest {
    table
        .0
        .get(usize::from(u16::from(kind)))
        .copied()
        .unwrap_or(NodeInterest::Visit)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkEvent {
    Enter(KindBits, ByteSpan),
    EnterAncestor(KindBits),
    Leaf(KindBits, ByteSpan),
    Leave(KindBits),
}

struct TraceVisitor {
    events: Vec<WalkEvent>,
}

impl<'ast> PreorderVisitorServicePort<PyNode<'ast>> for TraceVisitor {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, _node: PyNode<'ast>, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.events.push(WalkEvent::Enter(facts.kind, facts.span));
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: PyNode<'ast>,
        kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        self.events.push(WalkEvent::EnterAncestor(kind));
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: PyNode<'ast>) {
        let kind = schemas::node_kind_bits(node.ast, node.strings);
        self.events.push(WalkEvent::Leave(kind));
    }

    fn visit_leaf(&mut self, _node: PyNode<'ast>, facts: NodeFacts) -> Result<(), WalkError> {
        self.events.push(WalkEvent::Leaf(facts.kind, facts.span));
        Ok(())
    }
}

fn reference_preorder(
    root: PyNode<'_>,
    source_len: Offset,
    table: &PyInterestTable,
) -> Vec<WalkEvent> {
    enum Step<'a> {
        Enter(PyNode<'a>),
        Leave(KindBits),
    }

    let mut events = Vec::new();
    let mut stack = vec![Step::Enter(root)];
    let mut kids = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            Step::Leave(kind) => events.push(WalkEvent::Leave(kind)),
            Step::Enter(node) => {
                let kind = schemas::node_kind_bits(node.ast, node.strings);
                let interest = table_get(table, kind);
                if interest == NodeInterest::SkipSubtree {
                    continue;
                }
                let leaf = schemas::is_leaf(node.ast);
                let span = match node.parent {
                    ParentNode::Root => ByteSpan {
                        start: Offset::from(0_u32),
                        end: source_len,
                    },
                    ParentNode::Node(_) => {
                        let range = Ranged::range(&node.ast);
                        ByteSpan {
                            start: Offset::from(range.start().to_u32()),
                            end: Offset::from(range.end().to_u32()),
                        }
                    }
                };
                match interest {
                    NodeInterest::SkipSubtree => continue,
                    NodeInterest::DescendOnly => {
                        if leaf == Flag::Raised {
                            continue;
                        }
                    }
                    NodeInterest::AncestorsOnly => {
                        if leaf == Flag::Raised {
                            continue;
                        }
                        events.push(WalkEvent::EnterAncestor(kind));
                        stack.push(Step::Leave(kind));
                    }
                    NodeInterest::Visit if leaf == Flag::Raised => {
                        events.push(WalkEvent::Leaf(kind, span));
                        continue;
                    }
                    NodeInterest::Visit => {
                        events.push(WalkEvent::Enter(kind, span));
                        stack.push(Step::Leave(kind));
                    }
                }
                kids.clear();
                children::push_children(node, &mut kids);
                for child in kids.iter().rev().copied() {
                    stack.push(Step::Enter(child));
                }
            }
        }
    }
    events
}

#[test]
fn deep_attribute_chain_walks_iteratively_on_512kib_thread_stack() {
    const DEPTH: usize = 4_000_usize;
    let mut source = String::with_capacity(DEPTH * 2_usize + 4_usize);
    source.push('x');
    for _ in 0_usize..DEPTH {
        source.push_str(".a");
    }
    source.push('\n');

    let parsed = ruff_python_parser::parse_unchecked(&source, ParseOptions::from(Mode::Module));
    assert_eq!(parsed.errors(), &[]);
    let source_len = Offset::from(u32::try_from(source.len()).expect("len fits u32"));
    let empty_ann = annotations::empty();
    let root_ast = match parsed.syntax() {
        Mod::Module(module) => AnyNodeRef::ModModule(module),
        Mod::Expression(expr) => AnyNodeRef::ModExpression(expr),
    };
    let root = PyNode {
        ast: root_ast,
        parent: ParentNode::Root,
        kind: schemas::node_kind_bits(root_ast, StringContext::Formatted),
        field: Field::None,
        field_code: FieldCode::from(Field::None),
        strings: StringContext::Formatted,
        origin: AnnotationOrigin::Main,
    };

    let all_visit = table_from_fn(|_| NodeInterest::Visit);
    let expected_all = reference_preorder(root, source_len, &all_visit);

    let attr_kind = syntax_types::kind_bits(Kind::Node(Node::Attribute));
    let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
    let expr_kind = syntax_types::kind_bits(Kind::Node(Node::Expr));
    let mixed = table_from_fn(|bits| {
        if bits == attr_kind || bits == name_kind {
            NodeInterest::Visit
        } else if bits == expr_kind {
            NodeInterest::AncestorsOnly
        } else {
            NodeInterest::DescendOnly
        }
    });
    let expected_mixed = reference_preorder(root, source_len, &mixed);

    std::thread::scope(|scope| {
        let handle = Builder::new()
            .name(String::from("py-deep-walk"))
            .stack_size(512_usize * 1_024_usize)
            .spawn_scoped(scope, || {
                let mut full_visitor = TraceVisitor { events: Vec::new() };
                run_walk(
                    root,
                    source_len,
                    &empty_ann,
                    &all_visit,
                    &all_visit,
                    &mut full_visitor,
                )
                .expect("iterative deep walk succeeds without stack overflow");

                let mut mixed_visitor = TraceVisitor { events: Vec::new() };
                run_walk(
                    root,
                    source_len,
                    &empty_ann,
                    &mixed,
                    &mixed,
                    &mut mixed_visitor,
                )
                .expect("mixed interest deep walk succeeds without stack overflow");
                (full_visitor.events, mixed_visitor.events)
            })
            .expect("spawn 512 KiB stack thread");

        let (actual_all, actual_mixed) = handle.join().expect("thread completes");
        let attr_enters = actual_all
            .iter()
            .filter(|ev| matches!(ev, WalkEvent::Enter(kind, _) if *kind == attr_kind))
            .count();
        assert_eq!(attr_enters, DEPTH);
        assert_eq!(actual_all, expected_all);
        assert_eq!(actual_mixed, expected_mixed);
    });
}

struct FailOnLeafVisitor {
    leaves_seen: usize,
    fail_at: usize,
}

impl<'ast> PreorderVisitorServicePort<PyNode<'ast>> for FailOnLeafVisitor {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn enter(&mut self, _: PyNode<'ast>, _: NodeFacts) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }
    fn enter_ancestor(&mut self, _: PyNode<'ast>, _: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, _: PyNode<'ast>) {}
    fn visit_leaf(&mut self, _: PyNode<'ast>, _: NodeFacts) -> Result<(), WalkError> {
        self.leaves_seen += 1;
        if self.leaves_seen == self.fail_at {
            Err(WalkError::Library)
        } else {
            Ok(())
        }
    }
}

#[test]
fn leading_leaf_inline_dispatch_preserves_preorder_and_propagates_error() {
    let source = concat!(
        "def f(a, b):\n",
        "    x = a + g(1, h(2), 3)\n",
        "    return [x, f(a, b), y, z]\n",
    );
    let parsed = ruff_python_parser::parse_unchecked(source, ParseOptions::from(Mode::Module));
    assert_eq!(parsed.errors(), &[]);
    let source_len = Offset::from(u32::try_from(source.len()).expect("len fits u32"));
    let empty_ann = annotations::empty();
    let root_ast = match parsed.syntax() {
        Mod::Module(module) => AnyNodeRef::ModModule(module),
        Mod::Expression(expr) => AnyNodeRef::ModExpression(expr),
    };
    let root = PyNode {
        ast: root_ast,
        parent: ParentNode::Root,
        kind: schemas::node_kind_bits(root_ast, StringContext::Formatted),
        field: Field::None,
        field_code: FieldCode::from(Field::None),
        strings: StringContext::Formatted,
        origin: AnnotationOrigin::Main,
    };

    let all_visit = table_from_fn(|_| NodeInterest::Visit);
    let expected = reference_preorder(root, source_len, &all_visit);
    let mut actual = TraceVisitor { events: Vec::new() };
    run_walk(
        root,
        source_len,
        &empty_ann,
        &all_visit,
        &all_visit,
        &mut actual,
    )
    .expect("preorder walk succeeds");
    assert_eq!(actual.events, expected);

    // Also verify deferred Call range under DescendOnly / AncestorsOnly / SkipSubtree.
    let call_kind = syntax_types::kind_bits(Kind::Node(Node::Call));
    for call_interest in [
        NodeInterest::DescendOnly,
        NodeInterest::AncestorsOnly,
        NodeInterest::SkipSubtree,
    ] {
        let table = table_from_fn(|bits| {
            if bits == call_kind {
                call_interest
            } else {
                NodeInterest::Visit
            }
        });
        let expected_call = reference_preorder(root, source_len, &table);
        let mut actual_call = TraceVisitor { events: Vec::new() };
        run_walk(
            root,
            source_len,
            &empty_ann,
            &table,
            &table,
            &mut actual_call,
        )
        .expect("call-interest walk succeeds");
        assert_eq!(actual_call.events, expected_call);
    }

    let mut failing = FailOnLeafVisitor {
        leaves_seen: 0,
        fail_at: 1,
    };
    let res = run_walk(
        root,
        source_len,
        &empty_ann,
        &all_visit,
        &all_visit,
        &mut failing,
    );
    assert_eq!(res, Err(WalkError::Library));
    assert_eq!(
        failing.leaves_seen, 1,
        "must stop immediately after inline leaf error"
    );
}

#[derive(Clone, Default)]
struct TestPointSpy(Arc<Mutex<Vec<String>>>);

impl Instruments for TestPointSpy {
    type Start = ();
    fn enter(&self, point: PointName) -> Self::Start {
        self.0
            .lock()
            .expect("spy lock")
            .push(<&str>::from(point).to_owned());
    }
    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct QualCollector {
    names: Vec<(String, Option<String>)>,
    ann_child_count: usize,
    file_token_count: usize,
}

struct QualWalk<'a, T>(&'a mut QualCollector, &'a T);

impl<'a, T> From<(&'a mut QualCollector, &'a T)> for QualWalk<'a, T> {
    fn from((consumer, tree): (&'a mut QualCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for QualCollector {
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
        = QualWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for QualWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut ftoks = SyntaxTokenList(Vec::new());
        self.1.file_tokens(TokenSelection::All, &mut ftoks);
        self.0.file_token_count = ftoks.0.len();
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
        let attr_kind = syntax_types::kind_bits(Kind::Node(Node::Attribute));
        let const_kind = syntax_types::kind_bits(Kind::Node(Node::Constant));
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            kids.0.clear();
            self.1.children(node, &mut kids);
            if info.kind == const_kind && kids.0.len() >= 2 {
                self.0.ann_child_count += 1;
            }
            if info.kind == name_kind || info.kind == attr_kind {
                let owned = match self.1.fact(node, SyntaxProperty::QualifiedName)? {
                    SyntaxValue::Text(text) => Some(text.into_string()),
                    SyntaxValue::Absent
                    | SyntaxValue::Number(_)
                    | SyntaxValue::PatternStatus(_)
                    | SyntaxValue::BindingState(_)
                    | SyntaxValue::BindingAccess(_)
                    | SyntaxValue::Expression(_)
                    | SyntaxValue::FloatOrder { .. }
                    | SyntaxValue::Items(_) => None,
                };
                let qn_fact = self.1.fact_bytes(node, SyntaxProperty::QualifiedName)?;
                let borrowed = match SyntaxFactBytesView::from(&qn_fact) {
                    SyntaxFactBytesView::Bytes(bytes) => Some(
                        std::str::from_utf8(<&[u8]>::from(bytes))
                            .expect("utf8")
                            .to_owned(),
                    ),
                    SyntaxFactBytesView::Absent => None,
                };
                assert_eq!(owned, borrowed);
                self.0.names.push((format!("{:?}", info.span), owned));
            }
            for child in kids.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

fn open_py<P, C>(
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

#[test]
fn string_free_annotation_skip_and_zero_import_qualified_name_dormancy() {
    let spy = TestPointSpy::default();
    let nodes = crate::domain::node::factory::new(spy.clone());
    let adapter = factory::new(Settings::latest(), spy.clone(), nodes);
    let mut storage = adapter.storage();

    // 1. Zero-import file with non-builtins, comments containing quotes, and f-string.
    let mut col = QualCollector {
        names: Vec::new(),
        ann_child_count: 0,
        file_token_count: 0,
    };
    let src_no_import = b"# don't parse me\ndef f(x):\n    y = f\"{x}\"\n    return x.bar + y\n";
    assert_eq!(
        open_py(&adapter, &mut col, &mut storage, "plain.py", src_no_import),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(col.file_token_count > 0);
    assert_eq!(col.ann_child_count, 0);
    assert!(col.names.iter().all(|(_, qual)| qual.is_none()));
    assert!(
        !spy.0
            .lock()
            .expect("spy lock")
            .iter()
            .any(|point| point.contains(".semantic")),
        "zero-import non-builtin QualifiedName must not trigger Semantic"
    );

    // 2. Zero-import file WITH builtins and class __module__/__qualname__.
    let mut col_bi = QualCollector {
        names: Vec::new(),
        ann_child_count: 0,
        file_token_count: 0,
    };
    let src_bi = b"class C:\n    m = __module__\n    q = __qualname__\n    n = len([1])\n";
    assert_eq!(
        open_py(&adapter, &mut col_bi, &mut storage, "builtins.py", src_bi),
        Ok(SyntaxAcceptance::Accepted)
    );
    let found_quals: Vec<&str> = col_bi
        .names
        .iter()
        .filter_map(|(_, qual)| qual.as_deref())
        .collect();
    assert!(found_quals.contains(&"builtins.__module__"));
    assert!(found_quals.contains(&"builtins.__qualname__"));
    assert!(found_quals.contains(&"builtins.len"));

    // 3. Stringized annotations with `from __future__ import annotations`.
    let mut col_ann = QualCollector {
        names: Vec::new(),
        ann_child_count: 0,
        file_token_count: 0,
    };
    let src_ann = b"from __future__ import annotations\nimport os\ndef f(x: \"os.PathLike\") -> \"int\":\n    return 1\n";
    assert_eq!(
        open_py(&adapter, &mut col_ann, &mut storage, "ann.py", src_ann),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(col_ann.ann_child_count, 2);
    let ann_quals: Vec<&str> = col_ann
        .names
        .iter()
        .filter_map(|(_, qual)| qual.as_deref())
        .collect();
    assert!(ann_quals.contains(&"os.PathLike"));
    assert!(ann_quals.contains(&"builtins.int"));
}

struct StructuralOnlyVisitor {
    func_kind: KindBits,
    call_kind: KindBits,
    assign_kind: KindBits,
    cold_span: ByteSpan,
    seen_hot1: Vec<KindBits>,
    seen_cold: Vec<KindBits>,
    seen_hot2: Vec<KindBits>,
    hot1_span: ByteSpan,
    hot2_span: ByteSpan,
}

impl StructuralOnlyVisitor {
    fn record(&mut self, facts: NodeFacts) {
        if facts.span.start >= self.hot1_span.start && facts.span.end <= self.hot1_span.end {
            self.seen_hot1.push(facts.kind);
        } else if facts.span.start >= self.cold_span.start && facts.span.end <= self.cold_span.end {
            self.seen_cold.push(facts.kind);
        } else if facts.span.start >= self.hot2_span.start && facts.span.end <= self.hot2_span.end {
            self.seen_hot2.push(facts.kind);
        } else {
            // Outside the three function subtrees (for example the root ModModule node).
        }
    }
}

impl<'ast> PreorderVisitorServicePort<PyNode<'ast>> for StructuralOnlyVisitor {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        if kind == self.call_kind {
            NodeInterest::Visit
        } else if kind == self.func_kind || kind == self.assign_kind {
            NodeInterest::DescendOnly
        } else {
            NodeInterest::SkipSubtree
        }
    }

    fn enter(&mut self, _: PyNode<'ast>, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.record(facts);
        if facts.kind == self.func_kind && facts.span == self.cold_span {
            Ok(WalkDecision::DescendStructuralOnly)
        } else {
            Ok(WalkDecision::Descend)
        }
    }

    fn enter_ancestor(&mut self, _: PyNode<'ast>, _: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: PyNode<'ast>) {}

    fn visit_leaf(&mut self, _: PyNode<'ast>, facts: NodeFacts) -> Result<(), WalkError> {
        self.record(facts);
        Ok(())
    }
}

#[test]
fn descend_structural_only_prunes_cold_subtree_and_restores_active_table() {
    let source = concat!(
        "def hot1():\n",
        "    x = 1 + 2\n",
        "def cold():\n",
        "    y = f(a, b)\n",
        "def hot2():\n",
        "    z = 3 + 4\n",
    );
    let parsed = ruff_python_parser::parse_unchecked(source, ParseOptions::from(Mode::Module));
    assert_eq!(parsed.errors(), &[]);
    let source_len = Offset::from(u32::try_from(source.len()).expect("len fits u32"));
    let empty_ann = annotations::empty();
    let Mod::Module(module) = parsed.syntax() else {
        panic!("expected module");
    };
    let span_of = |idx: usize| -> ByteSpan {
        let range = module.body[idx].range();
        ByteSpan {
            start: Offset::from(range.start().to_u32()),
            end: Offset::from(range.end().to_u32()),
        }
    };
    let root = PyNode {
        ast: AnyNodeRef::ModModule(module),
        parent: ParentNode::Root,
        kind: const { syntax_types::kind_bits(Kind::Node(Node::Module)) },
        field: Field::None,
        field_code: FieldCode::from(Field::None),
        strings: StringContext::Formatted,
        origin: AnnotationOrigin::Main,
    };
    let func_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDef));
    let call_kind = syntax_types::kind_bits(Kind::Node(Node::Call));
    let assign_kind = syntax_types::kind_bits(Kind::Node(Node::Assign));
    let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
    let binop_kind = syntax_types::kind_bits(Kind::Node(Node::BinOp));

    let mut visitor = StructuralOnlyVisitor {
        func_kind,
        call_kind,
        assign_kind,
        hot1_span: span_of(0),
        cold_span: span_of(1),
        hot2_span: span_of(2),
        seen_hot1: Vec::new(),
        seen_cold: Vec::new(),
        seen_hot2: Vec::new(),
    };
    let active_table = table_from_fn(|bits| visitor.interest(bits));
    let structural_table = table_from_fn(|bits| visitor.structural_interest(bits));
    run_walk(
        root,
        source_len,
        &empty_ann,
        &active_table,
        &structural_table,
        &mut visitor,
    )
    .expect("structural-only walk succeeds");

    assert!(
        visitor.seen_hot1.contains(&binop_kind),
        "hot1 must use active_table and visit BinOp"
    );
    assert_eq!(
        visitor.seen_cold,
        vec![func_kind, call_kind],
        "cold subtree must prune Assign/Name/Constant via structural_table and visit only FunctionDef + Call"
    );
    assert!(
        !visitor.seen_cold.contains(&name_kind),
        "cold subtree must skip Name nodes"
    );
    assert!(
        visitor.seen_hot2.contains(&binop_kind),
        "hot2 after cold must restore active_table and visit BinOp"
    );
}
