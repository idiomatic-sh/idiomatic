//! Construct the component behind its contract.
use super::concepts::crossing_origins::interface::ProjectTables;
use super::concepts::demand::interface::DemandServicePort;
use super::concepts::file_lend::interface::FileLendServicePort;
use super::concepts::file_lend::interface::WholeFileOpeners;
use super::concepts::file_relations::interface::HostTables;
use super::concepts::file_visit::interface::FileVisitServicePort;
use super::interface::ScanServicePort;
use super::service::ScanService;
use instrumentation::Instruments;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Retain the chosen services across the lifetime of the scan worker.
pub(crate) fn new<Stores, Host, Project, Openers, Demand, Visit, Lend, I>(
    demand: Demand,
    visit: Visit,
    lend: Lend,
    openers: Openers,
    instruments: I,
) -> impl ScanServicePort<
    Instruments = I,
    Store = <Stores as StoreFactory>::Store,
    Host = Host,
    Project = Project,
>
where
    Stores: StoreFactory,
    Host: HostTables,
    Project: ProjectTables<I>,
    Openers: WholeFileOpeners<Instruments = I> + Send + Sync,
    I: Instruments,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<Stores>,
    Lend: FileLendServicePort<<Stores as StoreFactory>::Store, I>,
{
    ScanService::<Stores, Host, Project, _, _, _, _, _>::new(
        demand,
        visit,
        lend,
        openers,
        instruments,
    )
}
