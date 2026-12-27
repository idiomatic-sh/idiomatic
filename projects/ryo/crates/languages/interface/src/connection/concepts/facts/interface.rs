//! The runtime answers lent to the language consumer.
use super::types::NamedFillOutcomes;
use crate::author::concepts::token_words::types::TokenWordSpelling;
use crate::author::types::{ByteSlice, Bytes, ValidatedSource};
use crate::connection::concepts::fillers::interface::FillersServicePort;
use crate::connection::errors::WalkError;
use crate::connection::types::{FactAnswer, FileCompleteness, FillCompleteness, NamedRequest};
use instrumentation::Instruments;
use ryo_relations::catalog::types::Relation;
use ryo_relations::rows::types::{ColumnSet, RenderOutcome, RenderRequest, TextCarriage};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::TokenText;

/// Bind the provider chosen by this registration, without fixing its file lifetime.
pub trait FactsServicePort<I: Instruments>: Send + Sync {
    /// Borrow a decoded or as-written token without copying its spelling.
    fn spelling<'a>(
        &self,
        token: TokenText<'a>,
        source: &ValidatedSource<'a>,
        span: ByteSpan,
    ) -> TokenWordSpelling<'a>;
    /// Worker-specific deferred evaluation.
    type Session<'a, W>: From<(&'a Self, &'a W)> + WorkerFactsServicePort<Worker = W>
    where
        Self: 'a,
        W: FillersServicePort<Instruments = I> + 'a;
}
/// Lent per-file view through which the engine fills relations, renders findings, and reads notes.
pub trait WorkerFactsServicePort {
    /// Provider selected by the registration.
    type Worker: FillersServicePort;
    /// A file borrowed only for its visit.
    type File<'a, 'f>: FileFactsServicePort
    where
        Self: 'a,
        'f: 'a;
    /// Lend this worker’s typed file for lazy fact evaluation.
    fn open<'a, 'f>(
        &'a self,
        file: &'a mut <Self::Worker as FillersServicePort>::File<'f>,
    ) -> Self::File<'a, 'f>
    where
        'f: 'a;
    /// Token classification used by the visit before filling.
    fn spells(&self, kind: KindBits) -> TextCarriage;
}

/// Lazy facts for one model. Each output is bound before the corresponding request.
pub trait FileFactsServicePort {
    /// A catalog writer selected by the caller.
    type Fill<'a, T>: From<(&'a mut Self, &'a mut T)> + CatalogFillServicePort
    where
        Self: 'a,
        T: TableFill + 'a;
    /// Named result writers in request order.
    type Named<'a, 'b, T>: From<(&'a mut Self, &'a mut [&'b mut T])> + NamedFillServicePort
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;

    /// Reports syntax and lexical completeness of the walked file.
    fn completeness(&self) -> FileCompleteness;

    /// Reports whether file-wide fills are complete without eagerly building deferred semantic models.
    ///
    /// Per-relation partiality is reported lazily via `FactAnswer::Partial` when that relation is filled.
    fn fills_are_complete(&self) -> FillCompleteness;

    /// Writes per-file notes into `out`.
    fn notes(&mut self, tree: &FileColumns, bytes: ByteSlice<'_>, out: &mut Bytes);

    /// Renders one requested node into `words`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` if rendering fails due to a language error.
    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError>;
}

/// Fill a single selected table.
pub trait CatalogFillServicePort {
    /// Answer the requested relation for a selected column set, preserving partial evidence.
    fn fill_columns(
        self,
        relation: Relation,
        columns: &ColumnSet,
        words: &mut Dictionary,
    ) -> FactAnswer;
    /// Answer whether any row exists for the requested relation, preserving partial evidence.
    fn fill_exists(self, relation: Relation, words: &mut Dictionary) -> FactAnswer;
    /// Answer the requested relation for one equality key, preserving partial evidence.
    fn fill_key(
        self,
        relation: Relation,
        column: ColumnNumber,
        key: CellWord,
        words: &mut Dictionary,
    ) -> FactAnswer;
}

/// Batch answers for a language's named schemas.
pub trait NamedFillServicePort {
    /// Answer each requested schema exactly once.
    fn named(self, request: NamedRequest<'_, '_>) -> NamedFillOutcomes;
}
