//! Private typed fixtures of the TypeScript provider for unit tests.

pub(crate) mod contract;
pub(crate) mod contracts;
pub(crate) mod kinds;
#[cfg(test)]
pub(crate) mod manifest;
pub(crate) mod projects;
#[cfg(test)]
pub(crate) mod reading;
#[cfg(not(bless))]
mod relations;
pub(crate) mod workspaces;

use contract::{Expected, Fixtures, Unfilled};

/// The fixtures of the language for unit-test wiring.
#[must_use = "caller inspects the language fixture bundle"]
pub(crate) fn expected() -> Fixtures {
    Fixtures {
        kinds: kinds::shown(),
        relations: stated_relations(),
        manifests: Vec::new(),
        unfilled: stated_unfilled(),
    }
}

/// The rows each relation read from trees is held to.
#[cfg(not(bless))]
fn stated_relations() -> Vec<Expected> {
    relations::expected()
}

/// The rows each relation read from trees is held to: none while they are written (`--bless`).
#[cfg(bless)]
fn stated_relations() -> Vec<Expected> {
    Vec::new()
}

/// The columns of the relations the language reads that its fixtures cannot show filled.
#[cfg(not(bless))]
fn stated_unfilled() -> Vec<Unfilled> {
    relations::unfilled()
}

/// The columns its fixtures cannot show filled: none while the rows are written (`--bless`).
#[cfg(bless)]
fn stated_unfilled() -> Vec<Unfilled> {
    Vec::new()
}

/// The same relation readers the provider selects, bound to the silent test worker.
pub(crate) fn quiet_readers() -> impl crate::domain::relations::interface::RelationReaders {
    crate::relation_readers(
        contract::QuietKit,
        name_facts(contract::QuietKit),
        syntax(contract::QuietKit),
        crate::domain::file_view::service::FileViewService::new(
            contract::QuietKit,
            ryo_language::CellsService,
        ),
        crate::domain::model::service::ModelService::new(
            contract::QuietKit,
            ryo_language::KeysService,
        ),
        ryo_language::KeysService,
    )
}

/// Name facts using the fixture’s worker and standard file encoding.
pub(crate) fn name_facts<I>(
    instruments: I,
) -> impl crate::domain::name_facts::interface::NameFacts + Clone
where
    I: ryo_language::Instruments,
{
    crate::domain::name_facts::service::NameFactsService::new(
        syntax(instruments.clone()),
        crate::domain::file_view::service::FileViewService::new(
            instruments.clone(),
            ryo_language::CellsService,
        ),
        ryo_language::TermsService,
        instruments,
    )
}

/// The worker's syntax reader with the standard decoder.
pub(crate) fn syntax<I>(
    instruments: I,
) -> crate::domain::syntax_reading::service::SyntaxReadingService<
    I,
    crate::domain::file_view::service::FileViewService<I, ryo_language::CellsService>,
    ryo_language::DecodedService,
>
where
    I: ryo_language::Instruments,
{
    crate::domain::syntax_reading::service::SyntaxReadingService::new(
        instruments.clone(),
        crate::domain::file_view::service::FileViewService::new(
            instruments,
            ryo_language::CellsService,
        ),
        ryo_language::DecodedService,
    )
}

/// Manifest path and symbol operations used by the project fixtures.
pub(crate) fn packages() -> crate::domain::packages::service::PackagesService<
    contract::QuietKit,
    ryo_language::SymbolTableService,
> {
    crate::domain::packages::service::PackagesService::new(
        contract::QuietKit,
        ryo_language::SymbolTableService,
    )
}

/// Catalog policy bound to the fixture's package operations.
pub(crate) fn catalogs() -> impl crate::domain::catalogs::interface::Catalogs + Clone {
    crate::domain::catalogs::service::CatalogsService::new(
        contract::QuietKit,
        packages(),
        crate::domain::catalogs::types::RequirementReader {
            packages: packages(),
        },
    )
}

/// The manifest projections and demand policy of the quiet provider.
pub(crate) fn manifests()
-> crate::domain::manifests::service::ManifestsService<contract::QuietKit, crate::QuietReaders> {
    crate::domain::manifests::service::ManifestsService::new(
        contract::QuietKit,
        crate::domain::manifests::interface::RowParts {
            packages: packages(),
            catalogs: crate::domain::catalogs::service::CatalogsService::new(
                contract::QuietKit,
                packages(),
                crate::domain::catalogs::types::RequirementReader {
                    packages: packages(),
                },
            ),
            links: crate::domain::links::service::LinksService::new(contract::QuietKit, packages()),
        },
    )
}
