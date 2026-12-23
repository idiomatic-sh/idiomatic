//! A document with a single production for each input byte.
use instrumentation::Instruments;
use ryo_engine::tree_cursor::concepts::file_visitor;
use ryo_engine::tree_cursor::{
    concepts::cursor_visitor::interface::{CursorVisitorServicePort, NodeVisitServicePort},
    factory,
    interface::TreeCursorServicePort as _,
    schema::{FileSelection, PreorderId, WalkAction},
};
use ryo_language::TokenDemand;
use ryo_language::walk::concepts::{
    syntax_stream::schema::{FileFlow, RawComment, SyntaxValue},
    syntax_tree::{
        interface::SyntaxTreeServicePort,
        schema::{NodeLookup, TokenLookup, TreeWork},
    },
    syntax_tree_provider::interface::{
        SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
    },
    syntax_visit::schema::SiblingSignificance,
    tree_consumer::interface::{TreeConsumerServicePort, TreeWalkServicePort as _},
};
use ryo_language::{
    ByteSpan, Count, FieldCode, KindBits, NameText, Offset, SyntaxProperty,
    connection::errors::WalkError,
};
use std::cell::Cell;
/// Byte grammar.
pub(crate) struct Bytes;
/// Consumer borrow.
pub(crate) struct Session<'a, C>(&'a mut C);
impl SyntaxTreeProviderServicePort for Bytes {
    type Storage = ();
    fn storage(&self) {}
    type Session<'a, C: TreeConsumerServicePort + 'a> = Session<'a, C>;
}
impl<'a, C> From<(&'a Bytes, &'a mut C, &'a mut ())> for Session<'a, C> {
    fn from((_, consumer, ()): (&'a Bytes, &'a mut C, &'a mut ())) -> Self {
        Self(consumer)
    }
}
impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for Session<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: &[u8],
        tokens: TokenDemand,
    ) -> Result<(), WalkError> {
        assert_eq!(
            tokens,
            TokenDemand::NodesOnly,
            "byte grammar has no lexemes"
        );
        C::Walk::from((&mut *self.0, &Document(file, source))).walk()
    }
}
/// Borrowed fixture.
pub(crate) struct Document<'a>(pub(crate) NameText<'a>, pub(crate) &'a [u8]);
impl SyntaxTreeServicePort for Document<'_> {
    type Node = usize;
    fn root(&self) -> usize {
        0
    }
    fn file(&self) -> NameText<'_> {
        self.0
    }
    fn source(&self) -> &[u8] {
        self.1
    }
    fn analysis_state(&self) -> TreeWork {
        TreeWork::default()
    }
    fn kind(&self, node: usize) -> KindBits {
        KindBits(u16::from(node != 0))
    }
    fn tag(&self, _: usize) -> KindBits {
        KindBits(0)
    }
    fn span(&self, node: usize) -> ByteSpan {
        ByteSpan {
            start: Offset(u32::try_from(node.saturating_sub(1)).unwrap_or(u32::MAX)),
            end: Offset(
                u32::try_from(if node == 0 { self.1.len() } else { node }).unwrap_or(u32::MAX),
            ),
        }
    }
    fn field(&self, _: usize) -> FieldCode {
        FieldCode(0)
    }
    fn ordinal(&self, node: usize) -> Count {
        Count(node.saturating_sub(1))
    }
    fn significant(&self, node: usize) -> Count {
        self.ordinal(node)
    }
    fn significance(&self, _: usize) -> SiblingSignificance {
        SiblingSignificance::Significant
    }
    fn parent(&self, node: usize) -> NodeLookup<usize> {
        if self.0 == "nested".into() && node > 0 {
            return NodeLookup::Found(self.1.get(node - 1).copied().map_or(0, usize::from));
        }
        if node == 0 {
            NodeLookup::Missing
        } else {
            NodeLookup::Found(0)
        }
    }
    fn first_child(&self, node: usize) -> NodeLookup<usize> {
        if self.0 == "nested".into() {
            return (1..=self.1.len())
                .find(|n| self.parent(*n) == NodeLookup::Found(node))
                .map_or(NodeLookup::Missing, NodeLookup::Found);
        }
        self.child(node, Count(0))
    }
    fn next_sibling(&self, node: usize) -> NodeLookup<usize> {
        if self.0 == "nested".into() {
            return (node + 1..=self.1.len())
                .find(|n| self.parent(*n) == self.parent(node))
                .map_or(NodeLookup::Missing, NodeLookup::Found);
        }
        if node == 0 {
            NodeLookup::Missing
        } else {
            self.child(0, Count(node))
        }
    }
    fn prev_sibling(&self, node: usize) -> NodeLookup<usize> {
        if node > 1 {
            NodeLookup::Found(node - 1)
        } else {
            NodeLookup::Missing
        }
    }
    fn child_count(&self, node: usize) -> Count {
        Count(if node == 0 { self.1.len() } else { 0 })
    }
    fn child(&self, node: usize, index: Count) -> NodeLookup<usize> {
        if index.0 < self.child_count(node).0 {
            NodeLookup::Found(index.0 + 1)
        } else {
            NodeLookup::Missing
        }
    }
    fn field_child_count(&self, node: usize, field: FieldCode) -> Count {
        if field.0 == 0 {
            self.child_count(node)
        } else {
            Count(0)
        }
    }
    fn field_child(&self, node: usize, field: FieldCode, index: Count) -> NodeLookup<usize> {
        if field.0 == 0 {
            self.child(node, index)
        } else {
            NodeLookup::Missing
        }
    }
    fn token_count(&self, _: usize) -> Count {
        Count(0)
    }
    fn token(&self, _: usize, _: Count) -> TokenLookup {
        TokenLookup::Missing
    }
    fn fact(&self, _: usize, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn diagnostics(&self) -> &[ByteSpan] {
        &[]
    }
}
/// Counts delivered leaves.
pub(crate) struct Leaves<'a>(pub(crate) &'a Cell<usize>);
impl CursorVisitorServicePort for Leaves<'_> {
    fn enter_file(&mut self, _: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Parse(TokenDemand::NodesOnly))
    }
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = Observe<'a, T>
    where
        Self: 'a;
}
/// Bound leaf counter.
pub(crate) struct Observe<'a, T>(&'a Cell<usize>, &'a T);
impl<'a, T> From<(&'a mut Leaves<'_>, &'a T)> for Observe<'a, T> {
    fn from((visitor, tree): (&'a mut Leaves<'_>, &'a T)) -> Self {
        Self(visitor.0, tree)
    }
}
impl<T: SyntaxTreeServicePort> NodeVisitServicePort<T::Node> for Observe<'_, T> {
    fn visit(
        &mut self,
        node: T::Node,
        ancestors: &[T::Node],
        preorder_id: PreorderId,
    ) -> Result<WalkAction, WalkError> {
        if node != self.1.root() {
            assert!(
                ancestors == [self.1.root()],
                "leaf must have only the root as parent"
            );
            assert_eq!(
                preorder_id.0,
                u64::try_from(self.0.get()).map_err(|_error| WalkError::Library)? + 1,
                "dense leaf positions"
            );
            self.0.set(self.0.get() + 1);
        }
        Ok(WalkAction::Descend)
    }
}
/// Traverse a document and return the leaf count.
pub(crate) fn run(input: &[u8], kit: impl Instruments) -> Result<usize, WalkError> {
    let count = Cell::new(0);
    factory::new(
        Bytes,
        file_visitor::factory::new(Leaves(&count), kit.clone()),
        kit,
    )
    .walk_file("bytes".into(), input)?;
    Ok(count.get())
}
