//! Storage types for column-buffered catalog fills.

use crate::connection::types::{FactAnswer, PartialRows};
use core::marker::PhantomData;
use instrumentation::CountAmount;
use ryo_relations::{CatalogMembership, RelationsItem, Rows};
use ryo_table::CellWord;

/// Statically monomorphized fill callback avoiding `dyn Rows` indirect calls per row.
pub(crate) trait FillRunner<R: RelationsItem>
where
    CatalogMembership: From<[R; 0]>,
{
    /// Drives the fill directly against a concrete `Rows<R::Row>` sink.
    fn call(self, rows: &mut impl Rows<R::Row>) -> crate::connection::types::Fill;
}

/// Result of completing one column-buffered relation fill.
pub(crate) struct FillResult {
    /// Answer returned to the engine.
    pub answer: FactAnswer,
    /// Number of rows written into the sink.
    pub rows: CountAmount,
}

/// Monomorphized column-by-column `Rows` sink with zero indirect calls per row.
pub(crate) struct FillerWriter<'o, R, P>
where
    P: FnMut(&[CellWord]),
{
    /// Static monomorphized row push closure writing directly into column spares.
    pub push: &'o mut P,
    /// First partial evidence recorded by either `partial` or `partial_at`.
    pub partial: &'o mut Option<PartialRows>,
    /// Catalog relation item being filled.
    pub relation: PhantomData<fn() -> R>,
}
