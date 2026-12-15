//! Bind one checked walk and project to the caller's registration policy.

use super::service::RegistrationService;
use crate::author::concepts::symbol_table::interface::{SymbolTable, TokenWordWorkers};
use crate::walk::interface::WalkProviderServicePort;
use crate::{
    Dictionaries, Instruments, LanguageBuild, LanguageConnection, LanguageName,
    LanguageRegistration, NumberedWalk, OrdinaryRegistration, ProjectEngine,
    RegistrationServicePort, WalkFactoryServicePort,
};
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Bind the checked engines. The ordinary registrar needs its concrete pending type for From.
pub(crate) fn new<I, W, P, D, S, Tree>(
    name: LanguageName,
    build: LanguageBuild,
    walk: NumberedWalk<W, I, D, S>,
    project: P,
) -> impl RegistrationServicePort<Registered = LanguageConnection<Tree>>
+ for<'a> Into<<OrdinaryRegistration<S, Tree> as LanguageRegistration<I>>::Pending<'a, W, P, D>>
where
    I: Instruments,
    Tree: TreeReadServicePort,
    S: SymbolTable + Clone + Send + Sync + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I, Tree = Tree>>,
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

impl<W, I, D, P, S, Tree>
    From<(
        &mut OrdinaryRegistration<S, Tree>,
        LanguageName,
        LanguageBuild,
        NumberedWalk<W, I, D, S>,
        P,
    )> for RegistrationService<W, I, D, P, S>
where
    I: Instruments,
    Tree: TreeReadServicePort,
    S: SymbolTable + Clone + Send + Sync + 'static,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I, Tree = Tree>>,
{
    fn from(
        (_, name, build, walk, project): (
            &mut OrdinaryRegistration<S, Tree>,
            LanguageName,
            LanguageBuild,
            NumberedWalk<W, I, D, S>,
            P,
        ),
    ) -> Self {
        new(name, build, walk, project).into()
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
