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
pub(crate) struct Registered<I> {
    /// Registered language connections in deterministic provider order.
    connections: Arc<[LanguageConnection<I>]>,
}

impl<I: Instruments> Registered<I> {
    /// Borrows the registered language connections slice in provider order.
    #[must_use = "pass registered connections to LanguagePortService or RegisteredOpeners"]
    pub(crate) fn shared(&self) -> Arc<[LanguageConnection<I>]> {
        Arc::clone(&self.connections)
    }

    /// Builds a [`Languages`] collection from the registered connections.
    #[must_use = "pass Languages to LanguagePortService or Edge::new"]
    pub(crate) fn languages(&self) -> Languages<I> {
        Languages(self.connections.to_vec())
    }
}

/// Collector implementing [`LanguageRegistration`] to erase each provider's checked walk and
/// project engine into a [`LanguageConnection`] in registration order.
struct CliRegistration<I> {
    /// Accumulated language connections.
    connections: Vec<LanguageConnection<I>>,
}

impl<I: Instruments> LanguageRegistration<I> for CliRegistration<I> {
    type Registered = ();

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I, D>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        self.connections
            .push(walk.into_connection(name, build, project));
    }
}

/// Registry binding the process instrumentation kit once to connect every linked language provider.
#[derive(Clone, Debug)]
pub(crate) struct LanguageRegistry<I, D> {
    /// Measuring kit injected into every linked language registration.
    kit: I,
    /// Shared dictionary factory selected by the command line.
    dictionaries: D,
}

impl<I, D> LanguageRegistry<I, D> {
    /// Creates a language registry holding `kit`.
    #[must_use = "call connect() on LanguageRegistry to register the linked languages"]
    pub(crate) fn new(kit: I, dictionaries: D) -> Self {
        Self { kit, dictionaries }
    }
}

impl<I, D> LanguageRegistry<I, D>
where
    I: Instruments,
    D: ryo_language::Dictionaries<Instruments = I>,
{
    /// Registers every language provider this build links, in deterministic directory order.
    ///
    /// # Errors
    ///
    /// Returns [`FixedNamesError`] if any linked language declares invalid fixed vocabulary names.
    pub(crate) fn connect(&self) -> Result<Registered<I>, FixedNamesError> {
        let mut registrar = CliRegistration {
            connections: Vec::new(),
        };
        ryo_css::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_go::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_html::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_json::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_markdown::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_python::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_rust::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_toml::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        ryo_typescript::register(self.kit.clone(), self.dictionaries.clone(), &mut registrar)?;
        Ok(Registered {
            connections: Arc::from(registrar.connections),
        })
    }
}
