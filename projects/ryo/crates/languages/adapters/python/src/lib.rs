#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
pub mod settings;
mod types;

use domain::binding_facts::interface::BindingFacts as _;
use domain::lexical_facts::interface::LexicalFacts as _;
pub use types::PythonPoint;

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;

use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::packages::types::MetadataDemand;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use crate::outbound::manifest_reading::factory::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use crate::outbound::module_context::factory::filesystem;
use crate::outbound::notes::factory::postcard;
use crate::outbound::syntax::factory::ruff_python_parser;
use crate::settings::parser_settings::value::PythonParserSettings;
use domain::links::{interface::Links as _, service::LinksService};
use ryo_language::{
    FixedNamesError, Instruments, LanguageConnection, LanguageRegistration, ManifestFile,
    ManifestName,
};

use crate::domain::language::constants::PYTHON_MANIFESTS;

/// Factory building the five Python manifest readers for each project request.
#[derive(Clone, Copy, Debug, Default)]
struct PythonReaderFactory<I> {
    /// Measuring kit supplied by the linked provider.
    instruments: I,
}

impl<I: Instruments> ReaderFactory for PythonReaderFactory<I> {
    fn manifests(&self) -> &'static [ManifestName] {
        PYTHON_MANIFESTS
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        let pep621_reader = pep621(self.instruments.clone());
        let uv_reader = uv(self.instruments.clone());
        let poetry_reader = poetry(self.instruments.clone());
        let pip_reader = pip(
            self.instruments.clone(),
            AvailableManifests(available.to_vec()),
        );
        let pipenv_reader = pipenv(self.instruments.clone());
        for manifest in available {
            let Some(demand) = demand_of(manifest) else {
                continue;
            };
            if pep621_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pep621_reader.read(manifest, demand));
            }
            if uv_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, uv_reader.read(manifest, demand));
            }
            if poetry_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, poetry_reader.read(manifest, demand));
            }
            if pip_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pip_reader.read(manifest, demand));
            }
            if pipenv_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pipenv_reader.read(manifest, demand));
            }
        }
    }
}

/// Compose the same field projections for the normal walk and the replay walk.
fn node_fields<I>(instruments: I) -> impl domain::node_fields::interface::NodeFields + Send + Sync
where
    I: Instruments,
{
    domain::node_fields::service::NodeFieldsService::new(
        instruments.clone(),
        domain::expression_fields::service::ExpressionFieldsService::new(instruments),
    )
}

/// Links Python with default (`Latest`) parser settings and the caller's measuring kit.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn linked<I>(instruments: I) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    linked_with_settings(PythonParserSettings::default(), instruments)
}

/// Links Python with explicit parser settings and the caller's measuring kit.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn linked_with_settings<I>(
    settings: PythonParserSettings,
    instruments: I,
) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    let builder = model_builder(instruments.clone());
    let walk = PythonWalk {
        ports: WalkPorts {
            bindings: domain::binding_facts::service::BindingFactsService
                .writer(instruments.clone()),
            keyed: domain::keyed_rows::service::KeyedRowsService::new(instruments.clone()),
            lexical: domain::lexical_facts::service::LexicalFactsService
                .writer(instruments.clone()),
            evaluations: domain::annotation_evaluation::service::AnnotationEvaluationService::new(
                instruments.clone(),
            ),
            terminals: domain::terminal_facts::service::TerminalFactsService::new(
                instruments.clone(),
            ),
            shapes: domain::shape_facts::service::ShapeFactsService::new(instruments.clone()),
            keys: domain::key_facts::service::KeyFactsService::new(instruments.clone()),
            renderer: domain::rendering::service::RenderingService::new(instruments.clone()),
            types: domain::type_facts::service::TypeFactsService::new(instruments.clone()),
            layout: domain::layout_facts::service::LayoutFactsService::new(instruments.clone()),
            indentation: domain::indent_region::service::IndentRegionService::new(
                domain::layout_facts::service::LayoutFactsService::new(instruments.clone()),
                instruments.clone(),
            ),
            annotations: domain::string_annotations::service::StringAnnotationsService::new(
                builder.clone(),
                instruments.clone(),
            ),
            builder,
            language: domain::language::service::LanguageService::new(instruments.clone()),
            settings,
            syntax: ruff_python_parser(
                settings,
                instruments.clone(),
                node_fields(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments: instruments.clone(),
            brace_format: ruff_literal_braceformat(instruments.clone()),
            format_syntax: ruff_literal_cformat(instruments.clone()),
            literal_expression: ruff_string_annotation(instruments.clone()),
        },
    };
    let project = ProjectContract::new(ProjectPorts {
        manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService.resolver(instruments.clone()),
        namespace: domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        merging: domain::merging::service::MergingService::new(instruments.clone()),
        language: domain::language::service::LanguageService::new(instruments.clone()),
        readers: PythonReaderFactory {
            instruments: instruments.clone(),
        },
        module_context: filesystem(instruments.clone()),
        notes: postcard(instruments.clone()),
        instruments: instruments.clone(),
    });
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::PythonManifests,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers Python's concrete walk and project reader with `registrar` using default settings.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn register<I, R>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    register_with_settings(
        PythonParserSettings::default(),
        instruments,
        dictionaries,
        registrar,
    )
}

/// Registers Python's concrete walk and project reader with `registrar` using explicit settings.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn register_with_settings<I, R>(
    settings: PythonParserSettings,
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    let builder = model_builder(instruments.clone());
    let walk = PythonWalk {
        ports: WalkPorts {
            bindings: domain::binding_facts::service::BindingFactsService
                .writer(instruments.clone()),
            keyed: domain::keyed_rows::service::KeyedRowsService::new(instruments.clone()),
            lexical: domain::lexical_facts::service::LexicalFactsService
                .writer(instruments.clone()),
            evaluations: domain::annotation_evaluation::service::AnnotationEvaluationService::new(
                instruments.clone(),
            ),
            terminals: domain::terminal_facts::service::TerminalFactsService::new(
                instruments.clone(),
            ),
            shapes: domain::shape_facts::service::ShapeFactsService::new(instruments.clone()),
            keys: domain::key_facts::service::KeyFactsService::new(instruments.clone()),
            renderer: domain::rendering::service::RenderingService::new(instruments.clone()),
            types: domain::type_facts::service::TypeFactsService::new(instruments.clone()),
            layout: domain::layout_facts::service::LayoutFactsService::new(instruments.clone()),
            indentation: domain::indent_region::service::IndentRegionService::new(
                domain::layout_facts::service::LayoutFactsService::new(instruments.clone()),
                instruments.clone(),
            ),
            annotations: domain::string_annotations::service::StringAnnotationsService::new(
                builder.clone(),
                instruments.clone(),
            ),
            builder,
            language: domain::language::service::LanguageService::new(instruments.clone()),
            settings,
            syntax: ruff_python_parser(
                settings,
                instruments.clone(),
                node_fields(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments: instruments.clone(),
            brace_format: ruff_literal_braceformat(instruments.clone()),
            format_syntax: ruff_literal_cformat(instruments.clone()),
            literal_expression: ruff_string_annotation(instruments.clone()),
        },
    };
    let project = ProjectContract::new(ProjectPorts {
        manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService.resolver(instruments.clone()),
        namespace: domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        merging: domain::merging::service::MergingService::new(instruments.clone()),
        language: domain::language::service::LanguageService::new(instruments.clone()),
        readers: PythonReaderFactory {
            instruments: instruments.clone(),
        },
        module_context: filesystem(instruments.clone()),
        notes: postcard(instruments.clone()),
        instruments: instruments.clone(),
    });
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::PythonManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}

/// Bind all semantic stages once when linking a Python provider.
fn model_builder<I>(instruments: I) -> domain::model_view::types::ModelBuilder<I>
where
    I: Instruments,
{
    use domain::model_declarations::interface::ModelDeclarations as _;
    use domain::model_definitions::interface::ModelDefinitions as _;
    use domain::model_flow::interface::ModelFlow as _;
    use domain::model_lexical::interface::ModelLexical as _;
    use domain::model_reaching::interface::ModelReaching as _;
    use domain::model_resolution::interface::ModelResolution as _;
    use domain::model_view::interface::ModelView as _;

    let passes = domain::model_view::types::SemanticPasses {
        lexical: domain::model_lexical::service::ModelLexicalService.builder(instruments.clone()),
        declarations: domain::model_declarations::service::ModelDeclarationsService
            .builder(instruments.clone()),
        definitions: domain::model_definitions::service::ModelDefinitionsService
            .builder(instruments.clone()),
        resolution: domain::model_resolution::service::ModelResolutionService
            .builder(instruments.clone()),
        flow: domain::model_flow::service::ModelFlowService.builder(
            instruments.clone(),
            domain::model_reaching::service::ModelReachingService.builder(instruments.clone()),
        ),
        schedule: domain::model_schedule::service::ModelScheduleService::new(instruments.clone()),
    };
    domain::model_view::service::ModelViewService.builder(instruments, passes)
}
