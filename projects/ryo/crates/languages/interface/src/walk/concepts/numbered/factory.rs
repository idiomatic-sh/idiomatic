//! Bind one checked walk and project to the caller's registration policy.

use super::service::{PublicationService, RegistrationService};
use crate::author::concepts::symbol_table::interface::SymbolTable;
use crate::author::concepts::symbol_table::interface::TokenWordWorkers;
use crate::walk::interface::WalkProviderServicePort;
use crate::{
    Dictionaries, Instruments, LanguageConnection, NumberedWalk, ProjectEngine,
    RegistrationServicePort, WalkFactoryServicePort,
};

/// Bind the ordinary registration to its walk's original recorder.
pub(crate) fn new<I, W, P, D, S>(
    pending: RegistrationService<W, I, D, P, S>,
) -> impl RegistrationServicePort<Registered = LanguageConnection<I>>
where
    I: Instruments,
    S: SymbolTable + Send + Sync + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    PublicationService::new(pending.walk.instruments.clone(), pending)
}

impl<W, I, D, P, S: SymbolTable + Send + Sync + 'static> RegistrationServicePort
    for RegistrationService<W, I, D, P, S>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageConnection<I>;

    fn register(self) -> Self::Registered {
        new(self).register()
    }
}

impl<W, I, D, S: SymbolTable> NumberedWalk<W, I, D, S>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Bind a fresh collector to this registration's original recorder.
    pub(super) fn token_words(&self) -> <Self as TokenWordWorkers>::Collector<'_> {
        crate::author::concepts::symbol_table::factory::new(&self.table, &self.instruments)
    }
}
