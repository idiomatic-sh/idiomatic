//! Construct the component behind its contract.
use super::interface::FileVisitServicePort;
use super::service::FileVisitService;
use super::types::{FilePreparation, GroupPreparation};
use crate::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as Catalog;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::screen::interface::ScreenServicePort as Screen;
use instrumentation::Instruments;
use ryo_operators::run::interface::RunServicePort;
use ryo_programs::bind::interface::BindServicePort;

use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Bind preparation policies, the selected locator and worker resources.
pub fn new<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register, Exec>(
    preparation: FilePreparation<St, B, Sc>,
    locate: L,
    groups: GroupPreparation<Cat, Indexing, Register>,
    terms: T,
    dictionaries: D,
    table: Tab,
    hosts: Hosts,
    open_worker: Open,
    instruments: I,
) -> impl FileVisitServicePort<St, Locate = L, Worker = Exec>
where
    St: StoreFactory + Send + Sync,
    B: BindServicePort + Send + Sync,
    Sc: Screen,
    L: Locate + Clone + Send + Sync,
    Cat: Catalog + Send + Sync,
    T: Terms + Send + Sync,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Hosts: FileRelationsServicePort + Send + Sync,
    Indexing: UpfrontFillServicePort + Send + Sync,
    Register: CrossingOriginsServicePort + Send + Sync,
    I: Instruments,
    Open: Fn(St::Store) -> Exec + Send + Sync,
    Exec: RunServicePort<St::Store>,
{
    FileVisitService::new(
        preparation,
        locate,
        groups,
        terms,
        dictionaries,
        table,
        hosts,
        open_worker,
        instruments,
    )
}
