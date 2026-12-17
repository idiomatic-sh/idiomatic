//! Stream one relation into a column sink.
use super::types::FillResult;
use crate::connection::types::Fill;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort;

/// Lazily take spares, then submit the requested relation as one batch.
pub trait FillerWriterServicePort<R: RelationsItem>: RowsServicePort<R::Row>
where
    CatalogMembership: From<[R; 0]>,
{
    /// Finish the batch and preserve the first partial report.
    fn finish(self, outcome: Fill) -> FillResult;
}
