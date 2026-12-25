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

struct UnitTree {
    flow: FileFlow,
}

impl SyntaxTreeServicePort for UnitTree {
    type Node = usize;
    fn root(&self) -> Self::Node {
        0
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

struct UnitProvider(Rc<Cell<usize>>);
struct UnitSession<'a, C>(&'a UnitProvider, &'a mut C);

impl SyntaxTreeProviderServicePort for UnitProvider {
    type Storage = ();
    fn storage(&self) -> Self::Storage {}
    fn grammar(&self) -> ryo_language::connection::concepts::vocabulary::types::WalkVocabulary {
        ryo_language::connection::concepts::vocabulary::types::WalkVocabulary::default()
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
        _demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.0.set(self.0.0.get() + 1);
        let tree = UnitTree {
            flow: FileFlow::default(),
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
            selection: FileSelection::Parse(TokenDemand::NodesOnly, FlowDemand::Dormant),
            visited: Rc::clone(&visited),
        },
        Off,
    );
    let subject = factory::new(UnitProvider(Rc::clone(&parses)), walker, Off);
    check(subject);
    assert_eq!(parses.get(), 1);
    assert_eq!(visited.get(), 2);
}
