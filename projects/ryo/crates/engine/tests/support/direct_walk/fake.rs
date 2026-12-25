//! Alternate `direct_walk` provider and visitor doubles proving public DI substitution and refusal accounting.

use crate::direct_walk_fixture::TraceEntry;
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

/// Alternate tree with `u8` node handles proving public DI provider substitution with the same shape as `StaticProvider`.
struct CompactByteTree(FileFlow);

impl SyntaxTreeServicePort for CompactByteTree {
    type Node = u8;

    fn root(&self) -> Self::Node {
        0_u8
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let (kind, field, start, end) = match node {
            0_u8 => (1_u16, 0_u16, 0_u32, 10_u32),
            1_u8 => (2_u16, 1_u16, 0_u32, 6_u32),
            2_u8 => (3_u16, 2_u16, 6_u32, 10_u32),
            _ => panic!("invalid CompactByteTree node handle {node}"),
        };
        NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: start.into(),
                end: end.into(),
            },
        }
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node == 0_u8 {
            out.extend_from_slice(&[1_u8, 2_u8]);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node == 0_u8 {
            for child in [1_u8, 2_u8] {
                if self.node(child).field == field {
                    out.push(child);
                }
            }
        }
    }

    fn tokens(
        &self,
        _node: Self::Node,
        _selection: ryo_language::walk::concepts::syntax_tree::schema::TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
    }

    fn fact(&self, _node: Self::Node, _prop: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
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
        Ok(&self.0)
    }
}

/// Alternate provider proving public DI swap through `direct_walk::factory::new`.
pub(crate) struct SwapProvider;

/// Borrowed session for `SwapProvider`.
pub(crate) struct SwapSession<'a, C>(
    /// Bound consumer.
    &'a mut C,
);

impl SyntaxTreeProviderServicePort for SwapProvider {
    type Storage = ();

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary::default()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SwapSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SwapProvider, &'a mut C, &'a mut ())> for SwapSession<'a, C> {
    fn from((_provider, consumer, ()): (&'a SwapProvider, &'a mut C, &'a mut ())) -> Self {
        Self(consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SwapSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = CompactByteTree(FileFlow::default());
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Provider that rejects every parse before invoking the walker.
pub(crate) struct RejectingProvider;

/// Borrowed session for `RejectingProvider`.
pub(crate) struct RejectingSession;

impl SyntaxTreeProviderServicePort for RejectingProvider {
    type Storage = ();

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary::default()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RejectingSession
    where
        Self: 'a;
}

impl<'a, C> From<(&'a RejectingProvider, &'a mut C, &'a mut ())> for RejectingSession {
    fn from((_provider, _consumer, ()): (&'a RejectingProvider, &'a mut C, &'a mut ())) -> Self {
        Self
    }
}

impl SyntaxTreeSessionServicePort for RejectingSession {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        Err(WalkError::Rejected)
    }
}

/// Alternate visitor proving public DI swap through `file_walker::factory::new`.
pub(crate) struct CountingVisitor(
    /// Full five-field ordered trace captured for each visited production.
    pub(crate) Rc<RefCell<Vec<TraceEntry>>>,
);

/// Borrowed session for `CountingVisitor`.
pub(crate) struct CountingSession<'a, T>(
    /// Owning visitor.
    &'a mut CountingVisitor,
    /// Native read-only tree view.
    &'a T,
);

impl<'a, T> From<(&'a mut CountingVisitor, &'a T)> for CountingSession<'a, T> {
    fn from((visitor, tree): (&'a mut CountingVisitor, &'a T)) -> Self {
        Self(visitor, tree)
    }
}

impl WalkVisitorServicePort for CountingVisitor {
    fn enter_directory(&mut self, _dir: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Parse(
            TokenDemand::NodesOnly,
            FlowDemand::Dormant,
        ))
    }

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = CountingSession<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> NodeVisitorServicePort<T::Node> for CountingSession<'_, T> {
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
        self.0.0.borrow_mut().push((
            facts.kind.0,
            preorder_id.0,
            ancestor_kinds,
            sibling_kinds,
            sibling_index.0,
        ));
        Ok(WalkAction::Descend)
    }

    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Visitor that rejects a configured file name during selection and fails a configured node kind once.
pub(crate) struct RecoverableVisitor {
    /// File name that fails `enter_file`.
    pub(crate) fail_file: &'static str,
    /// Kind rejected during traversal while `reject_armed` is non-zero.
    pub(crate) reject_kind: u16,
    /// Remaining rejections to trigger before recovering.
    pub(crate) rejections_left: Rc<Cell<usize>>,
    /// Observed `(kind, preorder_id)` pairs for the last file.
    pub(crate) visited: Rc<RefCell<Vec<(u16, u64)>>>,
}

/// Borrowed session for `RecoverableVisitor`.
pub(crate) struct RecoverableSession<'a, T>(
    /// Owning visitor.
    &'a mut RecoverableVisitor,
    /// Native read-only tree view.
    &'a T,
);

impl<'a, T> From<(&'a mut RecoverableVisitor, &'a T)> for RecoverableSession<'a, T> {
    fn from((visitor, tree): (&'a mut RecoverableVisitor, &'a T)) -> Self {
        Self(visitor, tree)
    }
}

impl WalkVisitorServicePort for RecoverableVisitor {
    fn enter_directory(&mut self, _dir: NameText<'_>) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn enter_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError> {
        self.visited.borrow_mut().clear();
        if file.0 == self.fail_file {
            Err(WalkError::Rejected)
        } else {
            Ok(FileSelection::Parse(
                TokenDemand::NodesOnly,
                FlowDemand::Dormant,
            ))
        }
    }

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = RecoverableSession<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> NodeVisitorServicePort<T::Node> for RecoverableSession<'_, T> {
    fn preload_children(&self, _kind: KindBits) -> ChildPreload {
        ChildPreload::Skip
    }

    fn visit(&mut self, step: VisitStep<'_, T::Node>) -> Result<WalkAction, WalkError> {
        let VisitStep {
            facts, preorder_id, ..
        } = step;
        let _root = self.1.root();
        self.0
            .visited
            .borrow_mut()
            .push((facts.kind.0, preorder_id.0));
        let remaining = self.0.rejections_left.get();
        if facts.kind.0 == self.0.reject_kind && remaining > 0_usize {
            self.0.rejections_left.set(remaining - 1_usize);
            Err(WalkError::Rejected)
        } else {
            Ok(WalkAction::Descend)
        }
    }

    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}
