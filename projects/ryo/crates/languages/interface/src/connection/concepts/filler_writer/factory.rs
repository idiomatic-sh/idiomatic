//! Bind a worker's table storage and recorder.
use super::interface::{FillerWriterServicePort, ProducerServicePort};
use super::service::FillerWriterService;
use super::service::{BufferedColumnWriter, WriterPolicy};
use instrumentation::Instruments;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::interface::RelationsItem;
use ryo_table::table_fill::interface::TableFillServicePort;

/// Select one catalog item and the width of its encoded row.
pub fn new<'a, R: RelationsItem, const WIDTH: usize>(
    out: &'a mut (impl TableFillServicePort + ?Sized),
    cells: &'a impl CellsServicePort,
    producer: impl ProducerServicePort<R> + 'a,
    instruments: &'a impl Instruments,
) -> impl FillerWriterServicePort<Relation = R> + 'a
where
    CatalogMembership: From<[R; 0]>,
    R: 'a,
{
    struct Columns;
    impl<R: RelationsItem> WriterPolicy<R> for Columns
    where
        CatalogMembership: From<[R; 0]>,
    {
        type Writer<'a, P>
            = BufferedColumnWriter<'a, R, P>
        where
            P: FnMut(R::Row);
    }
    FillerWriterService::<R, _, _, _, _, Columns, WIDTH>::new(out, cells, producer, instruments)
}
