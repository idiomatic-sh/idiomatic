// this file is the command line's one registry of languages, generated from the directories of `../../languages/adapters`: it is the edge's composition of them.
//! The language providers this build links, one per adapter directory: each is linked for its
//! registration, which discovery finds, and is named nowhere else.

use instrumentation::Instruments;
#[cfg(test)]
use ryo_language::LanguageConnection;
use ryo_language::{FilesServicePort, FixedNamesError, Languages, OrdinaryRegistration};
use ryo_table::table::interface::TableServicePort as _;

/// Paired language connections registered once from the nine linked providers.
#[derive(Clone, Debug)]
pub(crate) struct Registered<I, Words, Trees> {
    /// Ordered connections shared by validation, scan and cross-file execution.
    pub(crate) languages: Languages,
    /// Dictionary factory selected for every walk and worker.
    pub(crate) dictionaries: Words,
    /// Factory for the worker trees.
    pub(crate) trees: Trees,
    /// Instruments shared with the workers.
    pub(crate) kit: I,
}

impl<I: Instruments, Words, Trees> Registered<I, Words, Trees> {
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

/// Registry binding the process instrumentation kit once to connect every linked language provider.
#[derive(Clone, Debug)]
pub(crate) struct LanguageRegistry<I, F, C> {
    /// Constructs each project classifier with the registry's instruments.
    files: F,
    /// Constructs the observation policy with the same instruments.
    context: C,
    /// Measuring kit injected into every linked language registration.
    kit: I,
}

impl<I, F, C, Classifier, Context> LanguageRegistry<I, F, C>
where
    I: Instruments,
    F: Fn(I) -> Classifier,
    C: Fn(I) -> Context,
    Classifier: FilesServicePort + Send + Sync + 'static,
    Context: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
{
    /// Select the kit used by both providers and their workers.
    #[must_use = "call connect() on LanguageRegistry to register the linked languages"]
    pub(crate) fn new(kit: I, files: F, context: C) -> Self {
        Self {
            files,
            context,
            kit,
        }
    }

    /// Registers every language provider this build links, in deterministic directory order.
    ///
    /// # Errors
    ///
    /// Returns [`FixedNamesError`] if any linked language declares invalid fixed vocabulary names.
    pub(crate) fn connect(
        self,
    ) -> Result<
        Registered<
            I,
            impl ryo_language::Dictionaries<Instruments = I>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
        FixedNamesError,
    > {
        let dictionaries = ryo_symbols::factory::new(self.kit.clone());
        let table = ryo_table::factory::new(
            self.kit.clone(),
            ryo_table::row_lookup::types::IndexSpare::default(),
        );
        let trees = ryo_tree::factory::new(self.kit.clone(), table.row_lookup());
        let mut registrar = OrdinaryRegistration(ryo_language::SymbolTableService, trees.clone());
        let connections = Vec::from([
            ryo_css::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_go::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_html::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_json::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_markdown::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_python::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
                ryo_python::settings::Settings::default(),
            )?,
            ryo_rust::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_toml::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
            ryo_typescript::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                dictionaries.clone(),
                &mut registrar,
            )?,
        ]);
        Ok(Registered {
            languages: Languages(connections),
            dictionaries,
            trees,
            kit: self.kit,
        })
    }
}

#[cfg(test)]
impl<I, F, C, Classifier, Context> LanguageRegistry<I, F, C>
where
    I: Instruments,
    F: Fn(I) -> Classifier,
    C: Fn(I) -> Context,
    Classifier: FilesServicePort + Send + Sync + 'static,
    Context: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
{
    /// Standalone links from the same provider list as the production registry.
    pub(crate) fn standalone_links(&self) -> Result<Vec<LanguageConnection>, FixedNamesError> {
        let table = ryo_table::factory::new(
            self.kit.clone(),
            ryo_table::row_lookup::types::IndexSpare::default(),
        );
        let trees = ryo_tree::factory::new(self.kit.clone(), table.row_lookup());
        let mut registrar = OrdinaryRegistration(ryo_language::SymbolTableService, trees);
        Ok(vec![
            ryo_css::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_go::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_html::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_json::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_markdown::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_python::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
                ryo_python::settings::Settings::default(),
            )?,
            ryo_rust::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_toml::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
            ryo_typescript::factory::new(
                self.kit.clone(),
                ryo_language::ProjectDependencies {
                    files: (self.files)(self.kit.clone()),
                    context: (self.context)(self.kit.clone()),
                },
                ryo_symbols::factory::new(self.kit.clone()),
                &mut registrar,
            )?,
        ])
    }
}
