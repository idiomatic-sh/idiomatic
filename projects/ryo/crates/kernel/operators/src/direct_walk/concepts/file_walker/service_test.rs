//! Unit tests for `FileWalkerService`.

use super::factory;
use super::interface::FileWalkerServicePort;
use crate::direct_walk::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use crate::direct_walk::schema::{ChildPreload, FileSelection, WalkAction};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup, NodeOperator, OperatorTag,
    SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxProperty};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct MiniTree {
    children_calls: Rc<Cell<usize>>,
    flow: FlowRegion,
}

struct MiniPreorderWalk<'a, V>(&'a MiniTree, &'a mut V);

impl<'a, V> From<(&'a MiniTree, &'a mut V)> for MiniPreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a MiniTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for MiniPreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let MiniPreorderWalk(_tree, _visitor) = self;
        Ok(())
    }
}

impl SyntaxTreeServicePort for MiniTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MiniPreorderWalk<'a, V>
    where
        Self: 'a;
    fn root(&self) -> Self::Node {
        0
    }
    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Lowered
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(u16::try_from(node + 1).expect("kind")),
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: 0_u32.into(),
                end: 1_u32.into(),
            },
        }
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        self.children_calls.set(self.children_calls.get() + 1);
        match node {
            0 => out.extend_from_slice(&[1, 2]),
            1 => out.extend_from_slice(&[3, 4]),
            _ => {}
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let base = out.len();
        self.children(node, out);
        let mut write_idx = base;
        for read_idx in base..out.len() {
            if self.node(out[read_idx]).field == field {
                out[write_idx] = out[read_idx];
                write_idx += 1;
            }
        }
        out.truncate(write_idx);
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Library)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        ryo_language::walk::concepts::syntax_tree::service::collect_file_tokens(
            self, selection, out,
        );
    }

    fn absent_node_mask(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks {
        ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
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

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Ok(self.flow.clone())
    }
}

type TraceRow = (u16, u64, Vec<u16>, Vec<u16>, usize);

struct SkipOneVisitor {
    skip_kind: KindBits,
    trace: Rc<RefCell<Vec<TraceRow>>>,
}
struct SkipOneSession<'a, T>(&'a mut SkipOneVisitor, &'a T);

impl<'a, T> From<(&'a mut SkipOneVisitor, &'a T)> for SkipOneSession<'a, T> {
    fn from((visitor, tree): (&'a mut SkipOneVisitor, &'a T)) -> Self {
        Self(visitor, tree)
    }
}

impl WalkVisitorServicePort for SkipOneVisitor {
    fn enter_directory(&mut self, _directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }
    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Parse)
    }
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = SkipOneSession<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> NodeVisitorServicePort<T::Node> for SkipOneSession<'_, T> {
    fn preload_children(&self, _kind: KindBits) -> ChildPreload {
        ChildPreload::Skip
    }
    fn visit(&mut self, step: VisitStep<'_, T::Node>) -> Result<WalkAction, WalkError> {
        let VisitStep {
            facts,
            ancestors,
            siblings,
            sibling_index,
            preorder_id,
            ..
        } = step;
        let sibling_kinds = siblings
            .iter()
            .map(|&sibling| self.1.node(sibling).kind.0)
            .collect();
        self.0.trace.borrow_mut().push((
            facts.kind.0,
            preorder_id.0,
            ancestors.iter().map(|frame| frame.kind.0).collect(),
            sibling_kinds,
            sibling_index.0,
        ));
        if facts.kind == self.0.skip_kind {
            Ok(WalkAction::SkipSubtree)
        } else {
            Ok(WalkAction::Descend)
        }
    }
    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

fn check(mut subject: impl FileWalkerServicePort, tree: &MiniTree) {
    assert_eq!(
        subject.select_directory("src".into()),
        Ok(WalkAction::Descend)
    );
    assert_eq!(
        subject.select_file("sample.rs".into()),
        Ok(FileSelection::Parse)
    );
    assert_eq!(drive(&mut subject, tree), Ok(()));
}

fn drive<W, T>(walker: &mut W, tree: &T) -> Result<(), WalkError>
where
    W: TreeConsumerServicePort,
    T: SyntaxTreeServicePort,
{
    W::Walk::from((walker, tree)).run()
}

#[test]
fn skip_subtree_never_requests_skipped_children_and_preserves_siblings() {
    let trace = Rc::new(RefCell::new(Vec::new()));
    let children_calls = Rc::new(Cell::new(0));
    let subject = factory::new(
        SkipOneVisitor {
            skip_kind: KindBits(2),
            trace: Rc::clone(&trace),
        },
        Off,
    );
    let tree = MiniTree {
        children_calls: Rc::clone(&children_calls),
        flow: FlowRegion::empty(),
    };
    check(subject, &tree);
    assert_eq!(
        *trace.borrow(),
        vec![
            (1, 0, vec![], vec![1], 0),
            (2, 1, vec![1], vec![2, 3], 0),
            (3, 2, vec![1], vec![2, 3], 1),
        ]
    );
    // Called only on node 0 (kind 1) and node 2 (kind 3), NEVER on skipped node 1 (kind 2).
    assert_eq!(children_calls.get(), 2);
}
