//! Construct the component behind its contract.
use super::interface::ScanServicePort;
use super::service::{ScanEnv, ScanService};
use crate::scan::concepts::{
    demand::service::FileDemandService, file_lend::service::FileLendService,
    file_visit::service::FileVisitService, rule_eval::service::RuleEvalService,
};
use crate::selection::types::ScanParts;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
/// Bind the caller-selected worker graph to the scan.
pub(crate) fn new<E, Pass>(
    parts: ScanParts<E, Pass>,
) -> impl ScanServicePort<
    Instruments = E::Instruments,
    Locate = E::Locate,
    Store = <E::Stores as StoreFactory>::Store,
    Host = E::Host,
    Project = E::Project,
>
where
    E: ScanEnv,
    Pass: super::concepts::screening_pass::interface::ScreeningPassServicePort<E::Instruments>,
{
    let ScanParts {
        pass,
        run,
        stores,
        bind,
        prepare_screens,
        locate,
        catalog,
        terms,
        operators,
        symbols,
        openers,
        instruments,
        dictionaries,
        table,
        trees,
    } = parts;
    let visit = FileVisitService::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores,
            bind,
            prepare_screens,
        },
        locate,
        catalog,
        terms,
        dictionaries.clone(),
        table.clone(),
        instruments.clone(),
    );
    let reader = ryo_tree::trees::interface::TreesServicePort::lookup(&trees);
    let nodes = RuleEvalService::new(
        run,
        operators,
        dictionaries.clone(),
        table.clone(),
        reader.clone(),
        instruments.clone(),
    );
    let lend = FileLendService::new(
        pass,
        nodes,
        symbols,
        dictionaries,
        table,
        reader.clone(),
        instruments.clone(),
    );
    ScanService::<E, Pass>::new(
        FileDemandService::new(instruments.clone()),
        visit,
        lend,
        openers,
        instruments,
    )
}
