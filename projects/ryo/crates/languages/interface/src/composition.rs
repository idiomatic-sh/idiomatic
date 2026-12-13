//! Standard language graph for edge registration and direct file readers.

use crate::author::concepts::project_context::service::{
    ProjectContextService, ProjectReceiptService,
};
use crate::author::concepts::symbol_table::service::{DerivedSymbolService, SymbolTableService};
use crate::author::errors::FixedNamesError;
use crate::connection::concepts::language_port::service::BoundLanguagePortService;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::service::ManifestDemandService;
use crate::connection::interface::Fillers;
use crate::project::concepts::linked::service::LinkedProjectService;
use crate::project::concepts::linked::types::RegisteredManifest;
use crate::project::service::ProjectEntryService;
use crate::{author, connection, walk};
use instrumentation::Instruments;
use ryo_relations::CatalogService;
use ryo_symbols::Dictionaries;

/// The standard walk configured by the language composition root.
pub type NumberedWalk<W, I, D> = walk::concepts::numbered::service::NumberedWalkService<
    W,
    I,
    D,
    CatalogService,
    ryo_relations::DescriptionService,
    author::concepts::token_words::service::TokenWordsService<
        I,
        DerivedSymbolService<SymbolTableService, I>,
    >,
    connection::concepts::filler_writer::service::ColumnFillService<I>,
    connection::concepts::language_connection::service::LanguageConnectionService<I>,
>;

/// Standard composition of the registered provider port.
pub type LanguagePortService<I> = BoundLanguagePortService<
    I,
    ProjectReceiptService<ProjectContextService, I>,
    author::concepts::candidate_inventory::service::CandidateInventoryService<I>,
    connection::concepts::project_rows::service::ProjectDeliveryService<I>,
    connection::concepts::languages::service::LanguagesService<
        I,
        connection::concepts::vocabulary::service::VocabularyService<I>,
    >,
>;

/// Direct file binding for fixtures and existing provider workers.
pub type WalkFiles<'w, W> = connection::service::BoundFiles<
    'w,
    W,
    connection::concepts::filler_writer::service::ColumnFillService<<W as Fillers>::Instruments>,
>;

impl<'w, W: Fillers> WalkFiles<'w, W> {
    /// Use the same recorder for direct reads and column dispatch.
    pub fn new(walk: &'w W, instruments: &'w W::Instruments) -> Self {
        Self::with_writer(
            walk,
            instruments,
            connection::concepts::filler_writer::service::ColumnFillService::new(
                instruments.clone(),
            ),
        )
    }
}

/// Linked project with the standard manifest, context and entry implementations.
pub type LinkedProject<P, I, D = RegisteredManifest> = LinkedProjectService<
    P,
    I,
    ProjectContextService,
    ManifestDemandService<I>,
    ProjectEntryService<P, I>,
    D,
>;

impl<W, I, D> NumberedWalk<W, I, D>
where
    W: walk::interface::WalkUseCase<Instruments = I>,
    I: Instruments,
    D: Dictionaries<Instruments = I>,
{
    /// Bind the standard relation, word, column and connection services to the provider's recorder.
    ///
    /// # Errors
    /// Invalid or duplicated fixed names prevent registration.
    pub fn from_walk(walk: W, dictionaries: D, instruments: I) -> Result<Self, FixedNamesError> {
        let ports = walk::concepts::numbered::types::NumberedPorts {
            catalog: CatalogService,
            description: ryo_relations::DescriptionService,
            tokens: author::concepts::token_words::service::TokenWordsService::new(
                instruments.clone(),
                DerivedSymbolService::new(SymbolTableService, instruments.clone()),
            ),
            columns: connection::concepts::filler_writer::service::ColumnFillService::new(
                instruments.clone(),
            ),
            connections:
                connection::concepts::language_connection::service::LanguageConnectionService::new(
                    instruments.clone(),
                ),
        };
        Self::new(walk, dictionaries, instruments, ports)
    }
}

/// Bind the shared project and vocabulary workers to a set of registered languages.
#[must_use = "retain the linked port for project reads and vocabulary export"]
pub fn language_port<I>(languages: Languages<I>, instruments: I) -> LanguagePortService<I>
where
    I: Instruments,
{
    use author::concepts::candidate_inventory::service::CandidateInventoryService;
    use connection::concepts::languages::service::LanguagesService;
    use connection::concepts::project_rows::service::ProjectDeliveryService;
    use connection::concepts::vocabulary::service::VocabularyService;

    LanguagePortService::new(
        languages,
        ProjectReceiptService::new(ProjectContextService, instruments.clone()),
        CandidateInventoryService::new(instruments.clone()),
        ProjectDeliveryService::new(instruments.clone()),
        LanguagesService::new(
            VocabularyService::new(instruments.clone()),
            instruments.clone(),
        ),
        instruments,
    )
}
