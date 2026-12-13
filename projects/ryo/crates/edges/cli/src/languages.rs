// this file is the command line's one registry of languages, generated from the directories of `../../languages/adapters`: it is the edge's composition of them.
//! The language providers this build links, one per adapter directory: each is linked for its
//! registration, which discovery finds, and is named nowhere else.

use instrumentation::Instruments;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Connected as _, FixedNamesError, LanguageBuild, LanguageConnection, LanguageName,
    LanguageRegistration, Languages, NumberedWalk, ProjectEngine, RegisteredWalk as _,
};

/// Paired language connections registered once from the nine linked providers.
#[derive(Clone, Debug)]
pub(crate) struct Registered<I> {
    /// Ordered connections shared by validation, scan and cross-file execution.
    pub(crate) languages: Languages<I>,
    /// Dictionary factory selected for every walk and worker.
    pub(crate) dictionaries: ryo_language::DictionaryFactory<I>,
    /// Factory for the worker trees.
    pub(crate) trees: ryo_tree::FileTreeFactory<I>,
    /// Instruments shared with the workers.
    pub(crate) kit: I,
}

impl<I: Instruments> Registered<I> {
    /// Directory exclusions declared by the registered languages in stable order.
    pub(crate) fn skipped(&self) -> std::collections::BTreeSet<&'static str> {
        self.languages
            .0
            .iter()
            .flat_map(|language| language.walk().skips())
            .map(|directory| <&'static str>::from(*directory))
            .collect()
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
pub(crate) struct LanguageRegistry<I> {
    /// Measuring kit injected into every linked language registration.
    kit: I,
}

impl<I: Instruments> LanguageRegistry<I> {
    /// Select the kit used by both providers and their workers.
    #[must_use = "call connect() on LanguageRegistry to register the linked languages"]
    pub(crate) fn new(kit: I) -> Self {
        Self { kit }
    }

    /// Registers every language provider this build links, in deterministic directory order.
    ///
    /// # Errors
    ///
    /// Returns [`FixedNamesError`] if any linked language declares invalid fixed vocabulary names.
    pub(crate) fn connect(self) -> Result<Registered<I>, FixedNamesError> {
        let dictionaries = ryo_language::DictionaryFactory::new(self.kit.clone());
        let mut registrar = CliRegistration {
            connections: Vec::new(),
        };
        ryo_css::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_go::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_html::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_json::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_markdown::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_python::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_rust::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_toml::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        ryo_typescript::register(self.kit.clone(), dictionaries.clone(), &mut registrar)?;
        Ok(Registered {
            languages: Languages(registrar.connections),
            dictionaries,
            trees: ryo_tree::FileTreeFactory::new(self.kit.clone()),
            kit: self.kit,
        })
    }
}

#[cfg(test)]
impl<I: Instruments> LanguageRegistry<I> {
    /// Standalone links from the same provider list as the production registry.
    pub(crate) fn standalone_links(&self) -> Result<Vec<LanguageConnection<I>>, FixedNamesError> {
        Ok(vec![
            ryo_css::linked(self.kit.clone())?,
            ryo_go::linked(self.kit.clone())?,
            ryo_html::linked(self.kit.clone())?,
            ryo_json::linked(self.kit.clone())?,
            ryo_markdown::linked(self.kit.clone())?,
            ryo_python::linked(self.kit.clone())?,
            ryo_rust::linked(self.kit.clone())?,
            ryo_toml::linked(self.kit.clone())?,
            ryo_typescript::linked(self.kit.clone())?,
        ])
    }
}
