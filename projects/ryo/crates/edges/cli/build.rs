//! Writes `src/languages.rs`, the one file that links the nine language crates, from the directories
//! of `../../languages/adapters`: every language crate is always linked and verified against
//! `Cargo.toml` so no language is listed by hand and none is forgotten. The file is kept in the
//! repository as it is written, and rewritten only when it changes.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

/// The directory of the language adapter crates, from this crate's.
const LANGUAGES: &str = "../../languages/adapters";

/// The head of the generated file, matching the `languages` template of the command line spec.
const HEAD: &str = "// this file is the command line's one registry of languages, generated from the directories of `../../languages/adapters`: it is the edge's composition of them.
//! The language providers this build links, one per adapter directory: each is linked for its
//! registration, which discovery finds, and is named nowhere else.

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
    #[must_use = \"call connect() on LanguageRegistry to register the linked languages\"]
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
";

/// The end of the generated file.
const TAIL: &str = "        ]);
        Ok(Registered {
            languages: Languages(connections),
            dictionaries,
            trees,
            kit: self.kit,
        })
    }
";

/// The public settings module signals a provider with typed configuration.
/// This edge chooses the defaults. Other callers may supply their own values.
fn settings(provider: &Path, name: &str) -> String {
    if provider.join("src/settings.rs").is_file() {
        format!("\n            ryo_{name}::settings::Settings::default(),")
    } else {
        String::new()
    }
}

/// Select the relation policies here, keeping discovery and the worker lifetime
/// identical for standalone and production registrations.
fn registration(text: &mut String, provider: &Path, name: &str) -> std::fmt::Result {
    let relations = match name {
        "css" => "ryo_language::TargetRoles {
                    targets: ryo_language::TargetsService,
                    unknown_symbol: |reason| {
                        ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason)
                    },
                }",
        "go" => "ryo_language::TermsService",
        "json" => "ryo_language::DecodedService",
        "markdown" => "ryo_language::TargetsService",
        "rust" => "ryo_language::ExpansionRoles {
                    elements: ryo_language::ElementReadsService,
                    decoded: ryo_language::DecodedService,
                    symbols: ryo_language::SymbolTableService,
                    names: ryo_language::NamesService,
                    builders: ryo_language::BuildersService,
                    expansion_marks: ryo_language::ExpansionMarksService,
                    shapes: ryo_language::ShapesService,
                    index: ryo_language::factory::new(observer).shapes(),
                }",
        "toml" => "()",
        "typescript" => "ryo_language::FlowRoles {
                    keys: ryo_language::KeysService,
                    flow_source: ryo_language::LosslessTreesService,
                }",
        "html" => "ryo_language::BaseRoles {
                    links: ryo_language::TargetsService,
                    base: ryo_language::author::concepts::targets::service::TargetResolutionService::owned(observer),
                }",
        _ => "",
    };
    writeln!(
        text,
        "
    /// Bind the {name} provider to this registry's selected policies.
    fn link_{name}(
        &self,
        dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
        registrar: &mut OrdinaryRegistration<
            ryo_language::SymbolTableService,
            impl ryo_language::FileTrees,
        >,
    ) -> Result<LanguageConnection, FixedNamesError> {{
        let project = || ryo_language::ProjectDependencies {{
            files: (self.files)(self.kit.clone()),
            context: (self.context)(self.kit.clone()),
        }};"
    )?;
    let input = if relations.is_empty() {
        "project()"
    } else {
        let source = match name {
            "rust" => "()",
            _ => "ryo_language::SourceTextService::owned(observer.clone())",
        };
        let diagnostics = match name {
            "rust" => "()",
            "html" => "ryo_language::DiagnosticRowsService::new(observer.clone(), words.clone())",
            _ => "ryo_language::DiagnosticRowsService::new(observer, words.clone())",
        };
        writeln!(
            text,
            "        let words = dictionaries.clone();
        let trees = ryo_language::LanguageRegistration::<I>::trees(registrar);
        let lookup = ryo_language::FileTrees::lookup(trees).clone();
        let selected = ryo_language::factory::new(ryo_language::WalkSelection {{
            instruments: self.kit.clone(),
            project,
            worker: move |observer: I| ryo_language::TextRoles {{
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: {source},
                diagnostics: {diagnostics},
                relations: {relations},
            }},
        }})
        .registration();"
        )?;
        "selected"
    };
    let config = settings(provider, name);
    if config.is_empty() {
        writeln!(
            text,
            "        ryo_{name}::factory::new(self.kit.clone(), {input}, dictionaries, registrar)"
        )?;
    } else {
        writeln!(
            text,
            "        ryo_{name}::factory::new(
            self.kit.clone(),
            {input},
            dictionaries,
            registrar,{config}
        )"
        )?;
    }
    writeln!(text, "    }}")
}

/// Discovers every language adapter crate and regenerates `src/languages.rs` when needed.
fn main() -> Result<(), String> {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Cargo archives carry the generated registry, but not sibling provider sources.
    // Keep directory discovery mandatory in a checkout; only Cargo's normalized package
    // can use the already generated file without rewriting packaged sources.
    let listing = std::fs::read_dir(crate_dir.join(LANGUAGES));
    let packaged = listing
        .as_ref()
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
    if packaged && crate_dir.join("Cargo.toml.orig").is_file() {
        let _: std::fs::Metadata = std::fs::metadata(crate_dir.join("src/languages.rs"))
            .map_err(|error| error.to_string())?;
        return writeln!(
            std::io::stdout().lock(),
            "cargo::rerun-if-changed=src/languages.rs"
        )
        .map_err(|error| error.to_string());
    }
    let manifest =
        std::fs::read_to_string(crate_dir.join("Cargo.toml")).map_err(|error| error.to_string())?;
    let mut names: Vec<String> = listing
        .map_err(|error| error.to_string())?
        .flatten()
        .filter(|entry| entry.path().join("Cargo.toml").is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut text = HEAD.to_owned();
    for name in &names {
        let dep_prefix = format!("ryo_{name} = ");
        if !manifest.lines().any(|line| line.starts_with(&dep_prefix)) {
            return Err(format!(
                "`{LANGUAGES}/{name}` has no dependency `ryo_{name}` in edges/cli/Cargo.toml"
            ));
        }
        writeln!(
            text,
            "            self.link_{name}(dictionaries.clone(), &mut registrar)?,"
        )
        .map_err(|error| error.to_string())?;
    }
    text.push_str(TAIL);
    for name in &names {
        registration(&mut text, &crate_dir.join(LANGUAGES).join(name), name)
            .map_err(|error| error.to_string())?;
    }
    text.push_str("}\n");
    text.push_str(
        "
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
",
    );
    for name in &names {
        writeln!(text, "            self.link_{name}(ryo_symbols::factory::new(self.kit.clone()), &mut registrar)?,")
            .map_err(|error| error.to_string())?;
    }
    text.push_str("        ])\n    }\n}\n");
    let file = crate_dir.join("src/languages.rs");
    let written = match std::fs::read_to_string(&file) {
        Ok(written) => Some(written),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    if written.as_deref() != Some(text.as_str()) {
        std::fs::write(&file, text).map_err(|error| error.to_string())?;
    }
    let mut out = std::io::stdout().lock();
    writeln!(out, "cargo::rerun-if-changed={LANGUAGES}").map_err(|error| error.to_string())?;
    writeln!(out, "cargo::rerun-if-changed=Cargo.toml").map_err(|error| error.to_string())
}
