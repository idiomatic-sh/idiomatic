//! Bind one checked walk and project to the caller's registration policy.

use super::service::RegistrationService;
use crate::author::concepts::symbol_table::interface::{SymbolTable, TokenWordWorkers};
use crate::walk::interface::WalkProviderServicePort;
use crate::{
    Dictionaries, Instruments, LanguageBuild, LanguageConnection, LanguageName,
    LanguageRegistration, NumberedWalk, OrdinaryRegistration, ProjectEngine,
    RegistrationServicePort, WalkFactoryServicePort,
};

/// Bind the checked engines. The ordinary registrar needs its concrete pending type for From.
pub(crate) fn new<I, W, P, D, S, Trees>(
    name: LanguageName,
    build: LanguageBuild,
    walk: NumberedWalk<W, I, D, S, Trees>,
    project: P,
) -> impl RegistrationServicePort<Registered = LanguageConnection>
+ for<'a> Into<<OrdinaryRegistration<S, Trees> as LanguageRegistration<I>>::Pending<'a, W, P, D>>
where
    I: Instruments,
    Trees: ryo_tree::trees::interface::TreesServicePort,
    S: SymbolTable + Clone + Send + Sync + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    RegistrationService {
        name,
        build,
        walk,
        project,
    }
}

impl<W, I, D, P, S, Trees>
    From<(
        &mut OrdinaryRegistration<S, Trees>,
        LanguageName,
        LanguageBuild,
        NumberedWalk<W, I, D, S, Trees>,
        P,
    )> for RegistrationService<W, I, D, P, S, Trees>
where
    I: Instruments,
    Trees: ryo_tree::trees::interface::TreesServicePort,
    S: SymbolTable + Clone + Send + Sync + 'static,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
{
    fn from(
        (_, name, build, walk, project): (
            &mut OrdinaryRegistration<S, Trees>,
            LanguageName,
            LanguageBuild,
            NumberedWalk<W, I, D, S, Trees>,
            P,
        ),
    ) -> Self {
        new(name, build, walk, project).into()
    }
}

impl<W, I, D, S: SymbolTable, Trees> NumberedWalk<W, I, D, S, Trees>
where
    Trees: ryo_tree::trees::interface::TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Bind a fresh collector to this registration's original recorder.
    pub(super) fn token_words(&self) -> <Self as TokenWordWorkers>::Collector<'_> {
        crate::author::concepts::symbol_table::factory::new(&self.table, &self.instruments)
    }
}
