//! Registration contract invoked by `link!` before walk erasure.
use super::schema::NumberedWalk;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::types::LanguageName;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Executes a registration once, after its inputs have been bound.
#[must_use = "the language is only registered when register is called"]
pub trait RegistrationServicePort {
    /// Result chosen by the caller's registration policy.
    type Registered;

    /// Consume the bound walk and project using the selected policy.
    fn register(self) -> Self::Registered;
}

/// Selects how to register each checked walk and its paired project engine.
pub trait LanguageRegistration<I: Instruments>: Sized {
    /// Tree storage selected by the registration owner.
    type Trees: TreesServicePort;
    /// Selected file storage and read policy.
    fn trees(&self) -> &Self::Trees;
    /// Policy shared by the registered walk and its readers.
    type Table: TokenWordsServicePort + Send + Sync + 'static;

    /// Select the symbol table for the next language.
    fn symbol_table(&self) -> Self::Table;

    /// A single registration bound to this caller and these concrete engines.
    type Pending<'a, W, P, D, E>: From<(
            &'a mut Self,
            LanguageName,
            LanguageBuild,
            NumberedWalk<W, I, D, Self::Table, Self::Trees, E>,
            P,
        )> + RegistrationServicePort
    where
        Self: 'a,
        W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: InternServicePort<Instruments = I>,
        E: CellsServicePort + Send + Sync + 'static,
        P: ProjectEngine + 'static;
}
