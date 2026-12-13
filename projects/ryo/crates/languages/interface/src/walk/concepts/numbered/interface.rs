//! Registration contract invoked by `link!` before walk erasure.

use crate::composition::NumberedWalk;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use crate::walk::interface::WalkUseCase;
use instrumentation::Instruments;
use ryo_relations::LanguageName;

/// Receives a validated `NumberedWalk` and `ProjectEngine` from `link!` prior to erasure.
pub trait LanguageRegistration<I: Instruments> {
    /// Value returned by `link!` for this registrar.
    type Registered;

    /// Registers one language's name, build, concrete `NumberedWalk`, and project engine.
    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I, D>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_symbols::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}
