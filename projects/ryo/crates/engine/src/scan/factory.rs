//! Construct the component behind its contract.
use super::concepts::{demand, file_lend, file_visit, rule_eval::service::RuleEvalService};
use super::interface::ScanServicePort;
use super::service::{ScanEnv, ScanService};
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
    let visit = file_visit::factory::new(
        file_visit::types::FilePreparation {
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
    let lend = file_lend::factory::new(
        pass,
        nodes,
        symbols,
        dictionaries,
        table,
        reader.clone(),
        instruments.clone(),
    );
    ScanService::<E, _, _, _>::new(
        demand::factory::new(instruments.clone()),
        visit,
        lend,
        openers,
        instruments,
    )
}
