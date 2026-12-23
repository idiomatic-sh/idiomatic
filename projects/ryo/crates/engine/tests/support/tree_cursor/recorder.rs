//! Record node identities independently from the position assigned by the engine.
use ryo_engine::tree_cursor::{
    concepts::cursor_visitor::interface::{CursorVisitorServicePort, NodeVisitServicePort},
    schema::{FileSelection, PreorderId, WalkAction},
};
use ryo_language::TokenDemand;
use ryo_language::{
    NameText, connection::errors::WalkError,
    walk::concepts::syntax_tree::interface::SyntaxTreeServicePort,
};
pub(crate) struct Trace<'b>(
    pub(crate) WalkAction,
    pub(crate) &'b mut Vec<(u32, u64, Vec<u32>)>,
);
impl CursorVisitorServicePort for Trace<'_> {
    fn enter_file(&mut self, _: NameText<'_>) -> Result<FileSelection, WalkError> {
        Ok(FileSelection::Parse(TokenDemand::NodesOnly))
    }
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = Record<'a, T>
    where
        Self: 'a;
}
pub(crate) struct Record<'a, T>(WalkAction, &'a mut Vec<(u32, u64, Vec<u32>)>, &'a T);
impl<'a, T> From<(&'a mut Trace<'_>, &'a T)> for Record<'a, T> {
    fn from((trace, tree): (&'a mut Trace<'_>, &'a T)) -> Self {
        Self(trace.0, trace.1, tree)
    }
}
impl<T: SyntaxTreeServicePort> NodeVisitServicePort<T::Node> for Record<'_, T> {
    fn visit(
        &mut self,
        node: T::Node,
        ancestors: &[T::Node],
        preorder_id: PreorderId,
    ) -> Result<WalkAction, WalkError> {
        let id = |n| {
            if n == self.2.root() {
                0
            } else {
                self.2.span(n).end.0
            }
        };
        self.1.push((
            id(node),
            preorder_id.0,
            ancestors.iter().copied().map(id).collect(),
        ));
        Ok(if id(node) == 1 {
            self.0
        } else {
            WalkAction::Descend
        })
    }
}
