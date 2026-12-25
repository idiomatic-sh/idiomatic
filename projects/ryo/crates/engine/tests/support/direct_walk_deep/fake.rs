//! Zero-allocation deep-chain provider and counting visitor for `direct_walk` allocation budgets.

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
use std::cell::Cell;
use std::rc::Rc;

/// Zero-allocation unpruned tree representing a linear chain of `depth` productions (`0..depth`).
struct DeepChainTree {
    /// Total depth of the unpruned chain.
    depth: usize,
    /// Empty flow graph for trait completeness.
    flow: FileFlow,
}

impl SyntaxTreeServicePort for DeepChainTree {
    type Node = usize;

    fn root(&self) -> Self::Node {
        0_usize
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let offset = u32::try_from(node).expect("chain depth fits in u32");
        NodeFacts {
            kind: KindBits(1_u16),
            field: FieldCode(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: offset.into(),
                end: (offset + 1_u32).into(),
            },
        }
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node + 1_usize < self.depth {
            out.push(node + 1_usize);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node + 1_usize < self.depth && self.node(node + 1_usize).field == field {
            out.push(node + 1_usize);
        }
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

/// Provider serving a deep unpruned chain of `depth` nodes without fixture allocations.
pub(crate) struct DeepChainProvider(
    /// Chain depth.
    pub(crate) usize,
);

/// Session for `DeepChainProvider`.
pub(crate) struct DeepChainSession<'a, C>(
    /// Provider reference.
    &'a DeepChainProvider,
    /// Bound consumer.
    &'a mut C,
);

impl SyntaxTreeProviderServicePort for DeepChainProvider {
    type Storage = ();

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary::default()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = DeepChainSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a DeepChainProvider, &'a mut C, &'a mut ())> for DeepChainSession<'a, C> {
    fn from((provider, consumer, ()): (&'a DeepChainProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for DeepChainSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = DeepChainTree {
            depth: self.0.0,
            flow: FileFlow::default(),
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Zero-allocation visitor counting visited nodes across files.
pub(crate) struct CountOnlyVisitor(
    /// Total visited production count across files.
    pub(crate) Rc<Cell<usize>>,
);

/// Session for `CountOnlyVisitor`.
pub(crate) struct CountOnlySession<'a>(
    /// Owning visitor.
    &'a mut CountOnlyVisitor,
);

impl<'a, T> From<(&'a mut CountOnlyVisitor, &'a T)> for CountOnlySession<'a> {
    fn from((visitor, _tree): (&'a mut CountOnlyVisitor, &'a T)) -> Self {
        Self(visitor)
    }
}

impl WalkVisitorServicePort for CountOnlyVisitor {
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
        = CountOnlySession<'a>
    where
        Self: 'a;
}

impl<N: Copy + Eq> NodeVisitorServicePort<N> for CountOnlySession<'_> {
    fn preload_children(&self, _kind: KindBits) -> ChildPreload {
        ChildPreload::Skip
    }

    fn visit(&mut self, _step: VisitStep<'_, N>) -> Result<WalkAction, WalkError> {
        self.0.0.set(self.0.0.get() + 1_usize);
        Ok(WalkAction::Descend)
    }

    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}
