//! Gate parsing before lending worker storage to a grammar provider.
use super::{
    concepts::file_visitor::interface::FileVisitorServicePort, interface::TreeCursorServicePort,
    schema::FileSelection,
};
use instrumentation::{Instruments, PointName};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::{NameText, connection::errors::WalkError};
/// Pre-parse decision.
enum CursorPoint {
    /// File selection only.
    Select,
}
impl From<CursorPoint> for PointName {
    fn from(point: CursorPoint) -> Self {
        match point {
            CursorPoint::Select => module_path!().into(),
        }
    }
}
/// Parser and selection state for one worker.
pub(super) struct TreeCursorService<P: SyntaxTreeProviderServicePort, V, I> {
    /// Caller-selected parser.
    provider: P,
    /// Retained parser buffers.
    storage: P::Storage,
    /// Consumer bound to the visitor.
    visitor: V,
    /// Selection clock.
    instruments: I,
}
impl<P: SyntaxTreeProviderServicePort, V, I: Instruments> TreeCursorService<P, V, I> {
    /// Allocate worker storage once.
    pub(super) fn new(provider: P, visitor: V, instruments: I) -> Self {
        let storage = provider.storage();
        Self {
            provider,
            storage,
            visitor,
            instruments,
        }
    }
}
impl<P: SyntaxTreeProviderServicePort, V: FileVisitorServicePort, I: Instruments>
    TreeCursorServicePort for TreeCursorService<P, V, I>
{
    fn walk_file(&mut self, file: NameText<'_>, source: &[u8]) -> Result<(), WalkError> {
        let start = self.instruments.enter(CursorPoint::Select.into());
        self.visitor.begin_file();
        let action = self.visitor.select_file(file);
        self.instruments.leave(start, &[]);
        let result = match action {
            Ok(FileSelection::Skip) => Ok(()),
            Ok(FileSelection::Parse(tokens)) => {
                P::Session::from((&self.provider, &mut self.visitor, &mut self.storage))
                    .open_tree(file, source, tokens)
            }
            Err(error) => Err(error),
        };
        self.visitor.finish_file();
        result
    }
}
