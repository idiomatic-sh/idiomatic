//! Bind one checked walk and project to the caller's registration policy.

use crate::author::concepts::symbol_table::interface::{
    OpenWordsServicePort as _, TokenWordWorkers,
};
use crate::author::concepts::symbol_table::service::{SymbolTableService, TokenWordsService};
use crate::walk::interface::WalkProviderServicePort;
use crate::{
    Dictionaries, Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk,
    ProjectEngine, RegistrationServicePort, WalkFactoryServicePort,
};

/// Prepare one registration without publishing the language.
pub(crate) fn new<I, R, W, P, D>(
    registrar: &mut R,
    name: LanguageName,
    build: LanguageBuild,
    walk: NumberedWalk<W, I, D>,
    project: P,
) -> impl RegistrationServicePort<Registered = R::Registered>
where
    I: Instruments,
    R: LanguageRegistration<I>,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    R::Pending::from((registrar, name, build, walk, project))
}

impl<W, I, D> TokenWordWorkers for NumberedWalk<W, I, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    type Collector<'a>
        = TokenWordsService<'a, SymbolTableService, I>
    where
        Self: 'a;
}

impl<W, I, D> NumberedWalk<W, I, D>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Bind a fresh collector to this registration's original recorder.
    pub(super) fn token_words(&self) -> <Self as TokenWordWorkers>::Collector<'_> {
        crate::author::concepts::symbol_table::factory::new(SymbolTableService, &self.instruments)
            .open()
    }
}
