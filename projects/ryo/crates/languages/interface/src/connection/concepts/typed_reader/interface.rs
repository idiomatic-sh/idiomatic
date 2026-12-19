//! Un-erased worker reader contract and its `NumberedConsumer` handle.

use super::types::NumberedFile;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::connection::errors::WalkError;
use crate::connection::types::VisitRequest;
#[cfg(test)]
use ryo_tree::tree_read::types::KindBits;

/// Typed consumer receiving a walked `NumberedFile` with a borrowed `FactSource`.
pub trait NumberedConsumerServicePort {
    /// Bind one deferred fact source before passing the file payload.
    type Session<'a, F>: From<(&'a mut Self, &'a mut F)> + ConsumeServicePort
    where
        Self: 'a,
        F: FactSource + 'a;
}

/// Delivers the file to the receiver selected for its model.
pub trait ConsumeServicePort {
    /// Consume one walked file and its interned symbols.
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols);
}

/// Un-erased worker reader opened from `NumberedWalk::open_typed`.
pub trait TypedReaderServicePort {
    /// Release retained syntax storage between batches.
    fn release_tree(&mut self);
    /// Inspect the retained file between requests during worker lifecycle tests.
    #[cfg(test)]
    fn retained_kinds(&self) -> &[KindBits];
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
    /// Discard any output from this file on error. The borrowed first model may
    /// have reached the consumer before a later callback invalidated the walk.
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError>;
}
