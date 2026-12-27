//! Deep-chain stack-safety and preorder equivalence tests for `ruff_tree::passes::walk`.

use super::super::schemas;
use super::super::types::{AnnotationOrigin, ParentNode, PyInterestTable, PyNode, StringContext};
use super::{annotations, children, walk};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{AnyNodeRef, Mod};
use ruff_python_parser::{Mode, ParseOptions};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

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
        let kind = syntax_types::kind_bits(schemas::node_kind(node.ast, node.strings));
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
                let kind = syntax_types::kind_bits(schemas::node_kind(node.ast, node.strings));
                let interest = table.get(kind);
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
                        let range = ruff_text_size::Ranged::range(&node.ast);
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
        field: Field::None,
        field_code: FieldCode::from(Field::None),
        strings: StringContext::Formatted,
        origin: AnnotationOrigin::Main,
    };

    let all_visit = PyInterestTable::from_fn(|_| NodeInterest::Visit);
    let expected_all = reference_preorder(root, source_len, &all_visit);

    let attr_kind = syntax_types::kind_bits(Kind::Node(Node::Attribute));
    let name_kind = syntax_types::kind_bits(Kind::Node(Node::Name));
    let expr_kind = syntax_types::kind_bits(Kind::Node(Node::Expr));
    let mixed = PyInterestTable::from_fn(|bits| {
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
        let handle = std::thread::Builder::new()
            .name(String::from("py-deep-walk"))
            .stack_size(512_usize * 1_024_usize)
            .spawn_scoped(scope, || {
                let mut full_visitor = TraceVisitor { events: Vec::new() };
                walk::walk_preorder(root, source_len, &empty_ann, &all_visit, &mut full_visitor)
                    .expect("iterative deep walk succeeds without stack overflow");

                let mut mixed_visitor = TraceVisitor { events: Vec::new() };
                walk::walk_preorder(root, source_len, &empty_ann, &mixed, &mut mixed_visitor)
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
