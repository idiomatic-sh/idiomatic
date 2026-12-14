//! The provider lends its file data. The engine binds lazy fact access.

use super::types::ParsedFile;
use crate::connection::interface::Fillers;

/// Receives a borrowed provider model while the parser's file state lives.
pub trait ParsedVisitServicePort<W: Fillers> {
    /// Lend one parsed file. The borrow of the model can end before its contents expire.
    fn visit<'file>(&mut self, file: ParsedFile<'file, W::Instruments, &mut W::File<'file>>)
    where
        W: 'file;
}
