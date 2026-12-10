// this file is the command line's one registry of languages, generated from the directories of `../../languages/adapters`: it is the edge's composition of them.
//! The language providers this build links, one per adapter directory: each is linked for its
//! registration, which discovery finds, and is named nowhere else.

use instrumentation::Instruments;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    FixedNamesError, LanguageBuild, LanguageConnection, LanguageName, LanguageRegistration,
    Languages, NumberedWalk, ProjectEngine,
};
use std::sync::Arc;

/// Paired language connections registered once from the nine linked providers.
#[derive(Clone, Debug)]
pub(crate) struct Registered {
    /// Registered language connections in deterministic provider order.
    connections: Arc<[LanguageConnection]>,
}

impl Registered {
    /// Borrows the registered language connections slice in provider order.
    #[must_use = "pass registered connections to LanguagePortService or RegisteredOpeners"]
    pub(crate) fn shared(&self) -> Arc<[LanguageConnection]> {
        Arc::clone(&self.connections)
    }

    /// Builds a [`Languages`] collection from the registered connections.
    #[must_use = "pass Languages to LanguagePortService or edge_at"]
    pub(crate) fn languages(&self) -> Languages {
        Languages(self.connections.to_vec())
    }
}

/// Collector implementing [`LanguageRegistration`] to erase each provider's checked walk and
/// project engine into a [`LanguageConnection`] in registration order.
#[derive(Default)]
struct CliRegistration {
    /// Accumulated language connections.
    connections: Vec<LanguageConnection>,
}

impl LanguageRegistration for CliRegistration {
    type Registered = ();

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
        P: ProjectEngine + 'static,
    {
        self.connections
            .push(LanguageConnection::new(name, build, walk, project));
    }
}

/// Registers every language provider this build links, in deterministic directory order.
///
/// # Errors
///
/// Returns [`FixedNamesError`] if any linked language declares invalid fixed vocabulary names.
pub(crate) fn connections<I>(kit: &I) -> Result<Registered, FixedNamesError>
where
    I: Instruments,
{
    let mut registrar = CliRegistration::default();
    ryo_css::register(kit.clone(), &mut registrar)?;
    ryo_go::register(kit.clone(), &mut registrar)?;
    ryo_html::register(kit.clone(), &mut registrar)?;
    ryo_json::register(kit.clone(), &mut registrar)?;
    ryo_markdown::register(kit.clone(), &mut registrar)?;
    ryo_python::register(kit.clone(), &mut registrar)?;
    ryo_rust::register(kit.clone(), &mut registrar)?;
    ryo_toml::register(kit.clone(), &mut registrar)?;
    ryo_typescript::register(kit.clone(), &mut registrar)?;
    Ok(Registered {
        connections: Arc::from(registrar.connections),
    })
}
