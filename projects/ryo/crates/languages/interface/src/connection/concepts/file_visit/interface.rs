//! The provider lends its file data. The engine binds lazy fact access.

use super::types::ParsedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::interface::{FactSource, Fillers};

/// Receives a borrowed provider model while the parser's file state lives.
pub trait ParsedVisitServicePort<W: Fillers> {
    /// Lend one parsed file. The borrow of the model can end before its contents expire.
    fn visit<'file>(&mut self, file: ParsedFile<'file, W::Instruments, &mut W::File<'file>>)
    where
        W: 'file;
}

/// Delivery at the point where the provider still owns a concrete fact source.
/// Only a sized source can be coerced to the registry callback's borrowed view.
pub(crate) trait FileDeliveryServicePort<I> {
    /// Lend the source while its parsed model is alive.
    fn deliver<F>(&mut self, file: NumberedFile<'_, I, F>, symbols: &mut Symbols)
    where
        F: FactSource<Instruments = I>;
}
