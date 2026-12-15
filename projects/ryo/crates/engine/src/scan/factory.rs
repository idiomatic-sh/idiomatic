//! Construct the component behind its contract.
use super::concepts::file_visit::types::FilePreparation;
use super::concepts::rule_eval::service::RuleEvalService;
use super::concepts::screening_pass::interface::ScreeningPassServicePort;
use super::concepts::{demand, file_lend, file_visit};
use super::interface::ScanServicePort;
use super::service::{ScanEnv, ScanService};
use crate::selection::types::ScanParts;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind the caller-selected worker graph to the scan.
pub(crate) fn new<E, Pass, Policy>(
    parts: ScanParts<E, Pass, Policy>,
) -> impl ScanServicePort<
    Instruments = E::Instruments,
    Store = <E::Stores as StoreFactory>::Store,
    Host = E::Host,
    Project = E::Project,
>
where
    E: ScanEnv,
    Policy: CompletenessServicePort<Operators = E::Operators> + Send + Sync,
    Pass: ScreeningPassServicePort<E::Instruments>,
{
    let ScanParts {
        pass,
        completeness,
        stores,
        bind,
        prepare_screens,
        locate,
        catalog,
        terms,
        symbols,
        openers,
        instruments,
        dictionaries,
        table,
        trees,
    } = parts;
    let visit = file_visit::factory::new(
        FilePreparation {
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
    let reader = TreesServicePort::lookup(&trees);
    let nodes = RuleEvalService::new(
        completeness,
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
