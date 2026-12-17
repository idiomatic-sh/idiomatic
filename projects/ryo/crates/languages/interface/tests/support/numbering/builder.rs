//! Select worker dependencies at the fixture boundary.
use core::fmt::Debug;
use instrumentation::Instruments;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::connection::concepts::facts::interface::FactsServicePort;
use ryo_language::connection::concepts::{facts, file_visit};
use ryo_language::walk::concepts::numbered;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::trees::interface::TreesServicePort;
/// Validate the supplied grammar before binding per-reader services.
pub(crate) fn new<I, W, D, S>(
    workers: W,
    dictionaries: D,
    select_table: impl FnOnce() -> S,
    kit: I,
    trees: impl TreesServicePort,
    cells: impl CellsServicePort + Send + Sync + 'static,
) -> Result<impl NumberedServicePort<Worker = W::Worker> + Debug, FixedNamesError>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    S: TokenWordsServicePort + Send + Sync + 'static,
{
    let worker = workers.worker();
    let checked = CheckedVocabulary::try_from((
        worker,
        dictionaries,
        ryo_language::author::factory::new,
        &kit,
    ))?;
    let visits = file_visit::factory::new(facts(cells, kit.clone()), kit.clone());
    let catalog = crate::fixture_terms::catalog(kit.clone());
    let description = description(kit.clone());
    Ok(numbered::factory::new(
        checked,
        workers,
        ReaderParts {
            tokens: select_table(),
            trees,
            visits,
        },
        kit,
        catalog,
        description,
    ))
}
/// Select the catalog description used for this fixture.
pub(crate) fn description(
    kit: impl Instruments,
) -> impl DescriptionServicePort + Send + Sync + 'static {
    description::factory::new(kit)
}

/// Share the selected writer policy between deferred file facts.
pub(crate) fn facts<I>(
    cells: impl CellsServicePort + Send + Sync + 'static,
    kit: I,
) -> impl FactsServicePort<I>
where
    I: Instruments,
{
    let writers =
        ryo_language::connection::concepts::filler_writer::factory::new(cells, kit.clone());
    facts::factory::new(writers, kit)
}
