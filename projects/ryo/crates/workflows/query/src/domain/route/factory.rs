//! Construct the `route` domain service behind its contract.

use super::interface::RouteServicePort;
use super::service::RouteService;
use instrumentation::Instruments;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan_family::interface::ScanFamilyServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;

/// Bind the selected openers and measurement recorder for file routing and host-table construction.
#[must_use = "supply the constructed RouteServicePort to dependent services"]
pub(crate) fn new<F, P, L, O, I>(
    openers: O,
    instruments: I,
) -> impl RouteServicePort<
    ScanFamily: ScanFamilyServicePort<
        Project = P,
        Stores = F,
        Locate = L,
        Openers = O,
        Instruments = I,
    >,
> + Clone
where
    F: TablesServicePort + Send + Sync,
    P: ProjectTablesServicePort<I> + 'static,
    L: LocateServicePort + Clone + Send + Sync,
    O: WholeFileOpenersServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
{
    RouteService::new(openers, instruments)
}
