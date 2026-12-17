//! Bind one checked walk and project to the caller's registration policy.

use super::service::RegistrationService;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use crate::walk::concepts::numbered::interface::{LanguageRegistration, RegistrationServicePort};
use crate::walk::concepts::numbered::schema::NumberedWalk;
use crate::walk::concepts::numbered::types::OrdinaryRegistration;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::types::LanguageName;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind the checked engines. The ordinary registrar needs its concrete pending type for From.
pub(crate) fn new<I, W, P, D, S, Trees>(
    name: LanguageName,
    build: LanguageBuild,
    walk: NumberedWalk<W, I, D, S, Trees, E>,
    project: P,
) -> impl RegistrationServicePort<Registered = LanguageConnection<NumberedWalk<W, I, D, S, Trees, E>, P>>
+ for<'a> Into<
    <OrdinaryRegistration<S, Trees> as LanguageRegistration<I>>::Pending<'a, W, P, D, E>,
>
where
    I: Instruments,
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    S: TokenWordsServicePort + Clone + Send + Sync + 'static,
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

impl<W, I, D, P, S, Trees, E>
    From<(
        &mut OrdinaryRegistration<S, Trees>,
        LanguageName,
        LanguageBuild,
        NumberedWalk<W, I, D, S, Trees, E>,
        P,
    )> for RegistrationService<W, I, D, P, S, Trees, E>
where
    I: Instruments,
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    S: TokenWordsServicePort + Clone + Send + Sync + 'static,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
{
    fn from(
        (_, name, build, walk, project): (
            &mut OrdinaryRegistration<S, Trees>,
            LanguageName,
            LanguageBuild,
            NumberedWalk<W, I, D, S, Trees, E>,
            P,
        ),
    ) -> Self {
        new(name, build, walk, project).into()
    }
}
