//! Typed column filling on the bound worker.
use crate::connection::concepts::filler_writer::types::FillResult;
use crate::connection::types::Fill;
use ryo_relations::{CatalogMembership, RelationsItem, Rows};

/// Statically monomorphized fill callback avoiding `dyn Rows` indirect calls per row.
pub(crate) trait FillRunner<R: RelationsItem>
where
    CatalogMembership: From<[R; 0]>,
{
    /// Drives the fill directly against a concrete `Rows<R::Row>` sink.
    fn call(self, rows: &mut impl Rows<R::Row>) -> Fill;
}

/// Drive a relation fill on the worker selected at registration.
pub(crate) trait ColumnFill: Send + Sync {
    /// Collect rows in spare columns and submit one batch on successful completion.
    fn run<R, const WIDTH: usize>(
        &self,
        out: &mut (impl ryo_table::TableFill + ?Sized),
        run: impl FillRunner<R>,
    ) -> FillResult
    where
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>;
}
