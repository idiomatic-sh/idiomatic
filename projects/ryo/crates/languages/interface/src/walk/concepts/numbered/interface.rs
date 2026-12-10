//! Registration contract invoked by `link!` before walk erasure.

use super::types::NumberedWalk;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use crate::walk::interface::WalkUseCase;
use instrumentation::Instruments;
use ryo_relations::LanguageName;

/// Receives a validated `NumberedWalk` and `ProjectEngine` from `link!` prior to erasure.
pub trait LanguageRegistration {
    /// Value returned by `link!` for this registrar.
    type Registered;

    /// Registers one language's name, build, concrete `NumberedWalk`, and project engine.
    fn register<W, I, P>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase,
        I: Instruments,
        P: ProjectEngine + 'static;
}
