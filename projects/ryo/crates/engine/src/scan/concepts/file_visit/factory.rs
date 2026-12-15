//! Construct the component behind its contract.
use super::interface::FileVisitServicePort;
use super::service::FileVisitService;
use super::types::{FilePreparation, GroupPreparation};
use crate::scan::concepts::crossing_origins::service::CrossingRegistrar;
use crate::scan::concepts::file_relations::service::{RelationWords, ScanCatalog};
use crate::scan::concepts::upfront_fill::service::UpfrontIndexer;
use crate::screen::interface::ScreenServicePort as Screen;
use instrumentation::Instruments;
use ryo_programs::bind::interface::BindServicePort;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::terms::interface::Terms;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Bind preparation policies, the selected locator and worker resources.
pub(crate) fn new<St, B, Sc, L, Cat, T, D, Tab, I>(
    preparation: FilePreparation<St, B, Sc>,
    locate: L,
    catalog: Cat,
    terms: T,
    dictionaries: D,
    table: Tab,
    instruments: I,
) -> impl FileVisitServicePort<St, Locate = L>
where
    St: StoreFactory + Send + Sync,
    B: BindServicePort + Send + Sync,
    Sc: Screen,
    L: Locate + Clone + Send + Sync,
    Cat: Catalog + Send + Sync,
    T: Terms + Send + Sync,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    I: Instruments,
{
    let groups = GroupPreparation {
        catalog: ScanCatalog::new(catalog, instruments.clone()),
        upfront: UpfrontIndexer::new(instruments.clone()),
        registrar: CrossingRegistrar::new(instruments.clone()),
    };
    let hosts = RelationWords::new(dictionaries.clone(), table);
    FileVisitService::new(
        preparation,
        locate,
        groups,
        terms,
        dictionaries,
        hosts,
        instruments,
    )
}
