//! Unit tests for `DirectWalkService`.

use super::concepts::file_walker;
use super::concepts::walk_visitor::interface::{
    NodeVisitorServicePort, VisitStep, WalkVisitorServicePort,
};
use super::factory;
use super::interface::DirectWalkServicePort;
use super::schema::{ChildPreload, FileSelection, WalkAction};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup, NodeOperator, OperatorTag,
    SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxTreeProviderServicePort,
    SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use std::cell::Cell;
use std::rc::Rc;

struct UnitTree {
    flow: FlowRegion,
}

struct UnitPreorderWalk<'a, V>(&'a UnitTree, &'a mut V);

impl<'a, V> From<(&'a UnitTree, &'a mut V)> for UnitPreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a UnitTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for UnitPreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let UnitPreorderWalk(_tree, _visitor) = self;
        Ok(())
    }
}

impl SyntaxTreeServicePort for UnitTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = UnitPreorderWalk<'a, V>
    where
        Self: 'a;
    fn root(&self) -> Self::Node {
        0
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node == 1 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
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
        if node == 0 {
            out.push(1);
        }
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node == 0 && field == FieldCode(0) {
            out.push(1);
        }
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

struct UnitProvider(Rc<Cell<usize>>);
struct UnitSession<'a, C>(&'a UnitProvider, &'a mut C);

impl SyntaxTreeProviderServicePort for UnitProvider {
    type Storage = ();
    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> String {
        String::from("direct-walk-unit-provider")
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = UnitSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a UnitProvider, &'a mut C, &'a mut ())> for UnitSession<'a, C> {
    fn from((provider, consumer, ()): (&'a UnitProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for UnitSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.0.set(self.0.0.get() + 1);
        let tree = UnitTree {
            flow: FlowRegion::empty(),
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

struct UnitVisitor {
    selection: FileSelection,
    visited: Rc<Cell<usize>>,
}
struct UnitVisit<'a, T>(&'a mut UnitVisitor, &'a T);

impl<'a, T> From<(&'a mut UnitVisitor, &'a T)> for UnitVisit<'a, T> {
    fn from((visitor, tree): (&'a mut UnitVisitor, &'a T)) -> Self {
        Self(visitor, tree)
    }
}

impl WalkVisitorServicePort for UnitVisitor {
    fn enter_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        if directory.0 == "fixtures" {
            Ok(WalkAction::SkipSubtree)
        } else {
            Ok(WalkAction::Descend)
        }
    }
    fn enter_file(&mut self, _file: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(self.selection)
    }
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = UnitVisit<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> NodeVisitorServicePort<T::Node> for UnitVisit<'_, T> {
    fn preload_children(&self, _kind: KindBits) -> ChildPreload {
        ChildPreload::Skip
    }
    fn visit(&mut self, _step: VisitStep<'_, T::Node>) -> Result<WalkAction, WalkError> {
        let _root = self.1.root();
        self.0.visited.set(self.0.visited.get() + 1);
        Ok(WalkAction::Descend)
    }
    fn finish(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

#[test]
fn pre_parse_skip_never_invokes_provider() {
    let parses = Rc::new(Cell::new(0));
    let visited = Rc::new(Cell::new(0));
    let walker = file_walker::factory::new(
        UnitVisitor {
            selection: FileSelection::Skip,
            visited: Rc::clone(&visited),
        },
        Off,
    );
    let mut service = factory::new(UnitProvider(Rc::clone(&parses)), walker, Off);
    assert_eq!(
        service.walk_file("ignored.d.ts".into(), b"export {}".as_slice().into()),
        Ok(SyntaxAcceptance::Undetermined)
    );
    assert_eq!(parses.get(), 0);
    assert_eq!(visited.get(), 0);
}

fn check(mut subject: impl DirectWalkServicePort) {
    assert_eq!(
        subject.enter_directory("fixtures".into()),
        Ok(WalkAction::SkipSubtree)
    );
    assert_eq!(
        subject.enter_directory("src".into()),
        Ok(WalkAction::Descend)
    );
    assert_eq!(
        subject.walk_file("main.ts".into(), b"x".as_slice().into()),
        Ok(SyntaxAcceptance::Accepted)
    );
}

#[test]
fn parse_selection_opens_tree_and_visits_all_productions() {
    let parses = Rc::new(Cell::new(0));
    let visited = Rc::new(Cell::new(0));
    let walker = file_walker::factory::new(
        UnitVisitor {
            selection: FileSelection::Parse,
            visited: Rc::clone(&visited),
        },
        Off,
    );
    let subject = factory::new(UnitProvider(Rc::clone(&parses)), walker, Off);
    check(subject);
    assert_eq!(parses.get(), 1);
    assert_eq!(visited.get(), 2);
}
