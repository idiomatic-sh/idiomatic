// this file is the command line's one registry of languages, generated from the directories of `../../languages/adapters`: it is the edge's composition of them.
//! The language providers this build links, one per adapter directory: each is linked for its
//! registration with the policies selected by this edge.

use instrumentation::Instruments;
use ryo_language::LanguageConnection;
use ryo_language::ProjectInputsServicePort as _;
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
            self.link_css(dictionaries.clone(), &mut registrar)?,
            self.link_go(dictionaries.clone(), &mut registrar)?,
            self.link_html(dictionaries.clone(), &mut registrar)?,
            self.link_json(dictionaries.clone(), &mut registrar)?,
            self.link_markdown(dictionaries.clone(), &mut registrar)?,
            self.link_python(dictionaries.clone(), &mut registrar)?,
            self.link_rust(dictionaries.clone(), &mut registrar)?,
            self.link_toml(dictionaries.clone(), &mut registrar)?,
            self.link_typescript(dictionaries.clone(), &mut registrar)?,
        ]);
        Ok(Registered {
            languages: Languages(connections),
            dictionaries,
            trees,
            kit: self.kit,
        })
    }

    /// Bind the css provider to this registry's selected policies.
    fn link_css(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: ryo_language::TargetRoles {
                    targets: ryo_language::TargetsService,
                    unknown_symbol: |reason| {
                        ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason)
                    },
                },
            },
        })
        .registration();
        ryo_css::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the go provider to this registry's selected policies.
    fn link_go(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: ryo_language::TermsService,
            },
        })
        .registration();
        ryo_go::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the html provider to this registry's selected policies.
    fn link_html(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer.clone(), words.clone()),
                relations: ryo_language::BaseRoles {
                    links: ryo_language::TargetsService,
                    base: ryo_language::author::concepts::targets::service::TargetResolutionService::owned(observer),
                },
            },
        })
        .registration();
        ryo_html::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the json provider to this registry's selected policies.
    fn link_json(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: ryo_language::DecodedService,
            },
        })
        .registration();
        ryo_json::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the markdown provider to this registry's selected policies.
    fn link_markdown(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: ryo_language::TargetsService,
            },
        })
        .registration();
        ryo_markdown::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the python provider to this registry's selected policies.
    fn link_python(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: (),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: ryo_python::settings::Settings::default(),
            },
        })
        .registration();
        ryo_python::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the rust provider to this registry's selected policies.
    fn link_rust(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: (),
                diagnostics: (),
                relations: ryo_language::ExpansionRoles {
                    elements: ryo_language::ElementReadsService,
                    decoded: ryo_language::DecodedService,
                    symbols: ryo_language::SymbolTableService,
                    names: ryo_language::NamesService,
                    builders: ryo_language::BuildersService,
                    expansion_marks: ryo_language::ExpansionMarksService,
                    shapes: ryo_language::ShapesService,
                    index: ryo_language::factory::new(observer).shapes(),
                },
            },
        })
        .registration();
        ryo_rust::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the toml provider to this registry's selected policies.
    fn link_toml(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: (),
            },
        })
        .registration();
        ryo_toml::factory::new(self.kit.clone(), selected, dictionaries, registrar)
    }

    /// Bind the typescript provider to this registry's selected policies.
    fn link_typescript(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {
        let project = || ryo_language::ProjectDependencies {
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        };
        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(observer.clone()),
                diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
                relations: ryo_language::FlowRoles {
                    keys: ryo_language::KeysService,
                    flow_source: ryo_language::LosslessTreesService,
                },
            },
        })
        .registration();
        ryo_typescript::factory::new(self.kit.clone(), selected, dictionaries, registrar)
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
            self.link_css(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_go(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_html(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_json(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_markdown(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_python(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_rust(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_toml(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
            self.link_typescript(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,
        ])
    }
}
