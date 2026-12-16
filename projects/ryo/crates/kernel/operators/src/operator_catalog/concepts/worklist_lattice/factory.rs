//! Bind finite order validation to the supplied table and reusable index.
use super::interface::WorklistLatticeServicePort;
use super::schema::Lattice;
use super::service::WorklistLatticeService;
use instrumentation::Instruments;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Borrow the original reader for the same lifetime as the worker's state index.
pub(crate) fn new<'a, I, T>(
    kit: &'a I,
    table: &'a T,
    index: &'a mut Lattice,
) -> impl WorklistLatticeServicePort + 'a
where
    I: Instruments,
    T: TableColumnsServicePort,
{
    WorklistLatticeService::new(kit, table, index)
}
