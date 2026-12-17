//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::connection::errors::WalkError;
use crate::connection::types::VisitRequest;

/// Typed consumer receiving a walked `NumberedFile` with a borrowed `FactSource`.
pub trait NumberedConsumerServicePort {
    /// Consumes one walked file and its fact source without wrapping the borrowed source.
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, symbols: &mut Symbols)
    where
        F: FactSource + ?Sized;
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReaderServicePort {
    /// Release retained syntax storage between batches.
    fn release_tree(&mut self);
    /// Bind the downstream receiver before the first request.
    type Session<'a, C>: From<(&'a mut Self, &'a mut C)> + VisitServicePort
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;
}

/// Retains the reader and consumer across visits.
pub trait VisitServicePort {
    /// Visit a single file and publish its model once.
    ///
    /// # Errors
    /// Reports an unsupported path, parser failure, or invalid delivery count.
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError>;
}
