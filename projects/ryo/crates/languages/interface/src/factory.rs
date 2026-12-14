//! Bind one checked walk and project to the caller's registration policy.

use crate::walk::interface::WalkProviderServicePort;
use crate::{
    Dictionaries, Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk,
    ProjectEngine, RegistrationServicePort, WalkFactoryServicePort,
};

/// Prepare one registration without publishing the language.
pub fn new<I, R, W, P, D>(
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
    crate::walk::concepts::numbered::factory::new(registrar, name, build, walk, project)
}
