//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::model_view::types::PythonWalk;
use crate::domain::packages::types::MetadataDemand;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::manifest_reading::factory::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use crate::outbound::module_context::factory::filesystem;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::factory::ruff_python_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::settings::parser_settings::value::PythonParserSettings;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{ManifestFile, ManifestName};

/// Reader factory combining all five Python manifest adapters for unit tests.
struct AllReaders;

impl ReaderFactory for AllReaders {
    fn manifests(&self) -> &'static [ManifestName] {
        crate::PYTHON_MANIFESTS
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        let pep621_reader = pep621(QuietKit);
        let uv_reader = uv(QuietKit);
        let poetry_reader = poetry(QuietKit);
        let pip_reader = pip(QuietKit, AvailableManifests(available.to_vec()));
        let pipenv_reader = pipenv(QuietKit);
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

/// Builds the concrete `WalkUseCase` over Python's default parser settings and quiet instruments.
#[must_use = "caller walks Python files through this use case"]
pub(crate) fn walk() -> PythonWalk<
    WalkPorts<
        impl SyntaxPort<QuietKit>,
        impl NotesPort,
        QuietKit,
        impl BraceFormatPort,
        impl FormatSyntaxPort,
        impl LiteralExpressionPort,
        <crate::types::PythonSemantics as crate::types::SemanticProvider<QuietKit>>::Builder,
        ryo_language::FillService<QuietKit>,
    >,
> {
    let settings = PythonParserSettings::default();
    let builder = crate::model_builder(QuietKit);
    PythonWalk {
        ports: WalkPorts {
            fills: ryo_language::FillService::new(QuietKit),
            bindings: crate::domain::binding_facts::service::BindingFactsService.writer(QuietKit),
            lexical: crate::domain::lexical_facts::service::LexicalFactsService.writer(QuietKit),
            keyed: crate::domain::keyed_rows::service::KeyedRowsService::new(QuietKit),
            evaluations:
                crate::domain::annotation_evaluation::service::AnnotationEvaluationService::new(
                    QuietKit,
                ),
            terminals: crate::domain::terminal_facts::service::TerminalFactsService::new(QuietKit),
            shapes: crate::domain::shape_facts::service::ShapeFactsService::new(QuietKit),
            keys: crate::domain::key_facts::service::KeyFactsService::new(QuietKit),
            renderer: crate::domain::rendering::service::RenderingService::new(QuietKit),
            types: crate::domain::type_facts::service::TypeFactsService::new(QuietKit),
            layout: crate::domain::layout_facts::service::LayoutFactsService::new(QuietKit),
            indentation: crate::domain::indent_region::service::IndentRegionService::new(
                crate::domain::layout_facts::service::LayoutFactsService::new(QuietKit),
                QuietKit,
            ),
            annotations: crate::domain::string_annotations::service::StringAnnotationsService::new(
                builder.clone(),
                QuietKit,
            ),
            builder,
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            settings,
            syntax: ruff_python_parser(settings, QuietKit, crate::node_fields(QuietKit)),
            notes: WalkNotes {
                facts: FactNotesService::new(QuietKit),
                codec: postcard(QuietKit),
            },
            instruments: QuietKit,
            brace_format: ruff_literal_braceformat(QuietKit),
            format_syntax: ruff_literal_cformat(QuietKit),
            literal_expression: ruff_string_annotation(QuietKit),
        },
    }
}

/// Builds the concrete `ProjectUseCase` with all five Python manifest adapters.
#[must_use = "caller resolves Python project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = crate::domain::links::types::Linked> {
    ProjectContract::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(QuietKit),
        links: LinksService.resolver(QuietKit),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            QuietKit,
        ),
        merging: crate::domain::merging::service::MergingService::new(QuietKit),
        language: crate::domain::language::service::LanguageService::new(QuietKit),
        readers: AllReaders,
        module_context: filesystem(QuietKit),
        notes: postcard(QuietKit),
        instruments: QuietKit,
    })
}
