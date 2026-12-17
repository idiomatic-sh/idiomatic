//! The provider lends its file data. The engine binds lazy fact access.

use super::types::NumberedVisitState;
use super::types::ParsedFile;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::errors::WalkError;
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Receives a borrowed provider model while the parser's file state lives.
pub trait ParsedVisitServicePort<W: Fillers> {
    /// Lend one parsed file. The borrow of the model can end before its contents expire.
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file;
}
/// Select the facts evaluator once for every parser callback on this worker.
pub trait ParsedFileVisitServicePort<I: Instruments>: Send + Sync {
    /// Check the delivery count after a successful parse.
    /// # Errors
    /// Reject providers that failed to deliver exactly one model.
    fn validate(&self, visits: Count) -> Result<(), WalkError>;
    /// Bind all policies and storage before the visitor receives the first file.
    type Session<'a, 'b, W, L, T, C>: From<(
            &'a Self,
            &'a W,
            &'a FieldNames,
            &'a mut NumberedVisitState<'b>,
            &'a mut C,
            &'a L,
            &'a T,
        )> + ParsedVisitServicePort<W>
    where
        Self: 'a,
        'b: 'a,
        W: Fillers<Instruments = I> + 'a,
        L: TreeLookupServicePort + 'a,
        T: TokenWordsServicePort + 'a,
        C: NumberedConsumer + 'a;
}
