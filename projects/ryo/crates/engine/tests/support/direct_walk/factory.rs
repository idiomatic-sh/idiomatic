//! Independent deterministic tree fixtures for `direct_walk` contract, allocation, and replay suites.

use ryo_engine::direct_walk::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use ryo_engine::direct_walk::schema::{ChildPreload, FileSelection, WalkAction};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FlowDemand, NodeFacts, NodeOperator, OperatorTag, SyntaxToken,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, KindBits, NameText, SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One recorded production delivery: `(kind, preorder_id, ancestor_kinds, sibling_kinds, sibling_index)`.
pub(crate) type TraceEntry = (u16, u64, Vec<u16>, Vec<u16>, usize);

/// Owned fixture node; borrowed `&'a StaticNode` handles make invalid node references unrepresentable.
pub(crate) struct StaticNode {
    /// Unique node identity within the fixture tree.
    id: usize,
    /// Immutable facts reported by `SyntaxTreeServicePort::node`.
    facts: NodeFacts,
    /// Direct children in source order.
    children: Vec<StaticNode>,
}

/// Borrowed copyable node handle into a `StaticTree`.
#[derive(Clone, Copy)]
pub(crate) struct StaticNodeRef<'a>(
    /// Borrowed node inside the owning provider's tree.
    &'a StaticNode,
);

impl PartialEq for StaticNodeRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl Eq for StaticNodeRef<'_> {}

/// Static tree fixture borrowing its provider's node tree with zero per-file cloning.
pub(crate) struct StaticTree<'a> {
    /// Borrowed root node.
    root: &'a StaticNode,
    /// Counter incremented every time `children()` is queried.
    children_calls: Rc<Cell<usize>>,
    /// Empty flow graph for trait completeness.
    flow: FileFlow,
}

impl<'a> SyntaxTreeServicePort for StaticTree<'a> {
    type Node = StaticNodeRef<'a>;

    fn root(&self) -> Self::Node {
        StaticNodeRef(self.root)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        node.0.facts
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        self.children_calls.set(self.children_calls.get() + 1_usize);
        out.extend(node.0.children.iter().map(StaticNodeRef));
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        self.children_calls.set(self.children_calls.get() + 1_usize);
        out.extend(
            node.0
                .children
                .iter()
                .filter(|child| child.facts.field == field)
                .map(StaticNodeRef),
        );
    }

    fn tokens(
        &self,
        _node: Self::Node,
        _selection: ryo_language::walk::concepts::syntax_tree::schema::TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Library)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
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

    fn has_token_kind(&self, _kind: KindBits) -> ryo_language::Flag {
        ryo_language::Flag::Raised
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Ok(&self.flow)
    }
}

/// Deterministic provider counting parses and child lookups.
pub(crate) struct StaticProvider {
    /// Owned root node shared across parses without cloning.
    root: StaticNode,
    /// Count of `open_tree` invocations.
    pub(crate) parse_calls: Rc<Cell<usize>>,
    /// Count of `SyntaxTreeServicePort::children` invocations.
    pub(crate) children_calls: Rc<Cell<usize>>,
}

impl StaticProvider {
    /// Build a deterministic tree `0 (kind 1) -> [1 (kind 2), 2 (kind 3)]`
    /// where node `1` has `branch_width` children (`kind 4`, `kind 5`, ...).
    pub(crate) fn tree(branch_width: usize) -> Self {
        let fact = |kind, field, start: u32, end: u32| NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: start.into(),
                end: end.into(),
            },
        };
        let mut branch_children = Vec::with_capacity(branch_width);
        for offset in 0_usize..branch_width {
            let kind = if offset % 2_usize == 0_usize {
                4_u16
            } else {
                5_u16
            };
            branch_children.push(StaticNode {
                id: 3_usize + offset,
                facts: fact(kind, 3_u16, 0_u32, 3_u32),
                children: Vec::new(),
            });
        }
        let root = StaticNode {
            id: 0_usize,
            facts: fact(1_u16, 0_u16, 0_u32, 10_u32),
            children: vec![
                StaticNode {
                    id: 1_usize,
                    facts: fact(2_u16, 1_u16, 0_u32, 6_u32),
                    children: branch_children,
                },
                StaticNode {
                    id: 2_usize,
                    facts: fact(3_u16, 2_u16, 6_u32, 10_u32),
                    children: Vec::new(),
                },
            ],
        };
        Self {
            root,
            parse_calls: Rc::new(Cell::new(0_usize)),
            children_calls: Rc::new(Cell::new(0_usize)),
        }
    }
}

/// Reusable worker storage counter.
pub(crate) struct StaticStorage(usize);

/// Borrowed session for `StaticProvider`.
pub(crate) struct StaticSession<'a, C>(
    /// Provider reference.
    &'a StaticProvider,
    /// Bound tree consumer.
    &'a mut C,
    /// Bound worker storage.
    &'a mut StaticStorage,
);

impl SyntaxTreeProviderServicePort for StaticProvider {
    type Storage = StaticStorage;

    fn storage(&self) -> Self::Storage {
        StaticStorage(0_usize)
    }

    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary::default()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = StaticSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a StaticProvider, &'a mut C, &'a mut StaticStorage)> for StaticSession<'a, C> {
    fn from(
        (provider, consumer, storage): (&'a StaticProvider, &'a mut C, &'a mut StaticStorage),
    ) -> Self {
        Self(provider, consumer, storage)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for StaticSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.parse_calls.set(self.0.parse_calls.get() + 1_usize);
        self.2.0 += 1_usize;
        let tree = StaticTree {
            root: &self.0.root,
            children_calls: Rc::clone(&self.0.children_calls),
            flow: FileFlow::default(),
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Deterministic visitor action selector driven by file selection and target kind.
#[derive(Clone, Copy)]
pub(crate) struct VisitorRule {
    /// Pre-parse file decision.
    pub(crate) file: FileSelection,
    /// Kind to skip (`0` means skip none).
    pub(crate) skip_kind: u16,
    /// Kind to reject (`0` means reject none).
    pub(crate) reject_kind: u16,
}

/// Visitor recording exact `(kind, preorder_id, ancestors, siblings, sibling_index)` traces.
pub(crate) struct TraceVisitor {
    /// Active rule driving file/node decisions.
    rule: VisitorRule,
    /// Shared ordered trace output.
    trace: Rc<RefCell<Vec<TraceEntry>>>,
}

impl TraceVisitor {
    /// Construct a tracing visitor and its shared trace handle.
    pub(crate) fn new(rule: VisitorRule) -> (Self, Rc<RefCell<Vec<TraceEntry>>>) {
        let trace = Rc::new(RefCell::new(Vec::new()));
        (
            Self {
                rule,
                trace: Rc::clone(&trace),
            },
            trace,
        )
    }
}

/// Per-file borrowed session for `TraceVisitor`.
pub(crate) struct TraceSession<'a, T>(
    /// Owning visitor.
    &'a mut TraceVisitor,
    /// Borrowed native tree view.
    &'a T,
);

impl<'a, T> From<(&'a mut TraceVisitor, &'a T)> for TraceSession<'a, T> {
    fn from((visitor, tree): (&'a mut TraceVisitor, &'a T)) -> Self {
        Self(visitor, tree)
    }
}

impl WalkVisitorServicePort for TraceVisitor {
    fn enter_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        if directory.0.starts_with("tests") {
            Ok(WalkAction::SkipSubtree)
        } else {
            Ok(WalkAction::Descend)
        }
    }

    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        self.trace.borrow_mut().clear();
        Ok(self.rule.file)
    }

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TraceSession<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> NodeVisitorServicePort<T::Node> for TraceSession<'_, T> {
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
        let ancestor_kinds = ancestors.iter().map(|frame| frame.facts.kind.0).collect();
        let sibling_kinds = siblings
            .iter()
            .map(|&sibling| self.1.node(sibling).kind.0)
            .collect();
        self.0.trace.borrow_mut().push((
            facts.kind.0,
            preorder_id.0,
            ancestor_kinds,
            sibling_kinds,
            sibling_index.0,
        ));
        if self.0.rule.reject_kind != 0_u16 && facts.kind.0 == self.0.rule.reject_kind {
            Err(WalkError::Rejected)
        } else if self.0.rule.skip_kind != 0_u16 && facts.kind.0 == self.0.rule.skip_kind {
            Ok(WalkAction::SkipSubtree)
        } else {
            Ok(WalkAction::Descend)
        }
    }

    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}
