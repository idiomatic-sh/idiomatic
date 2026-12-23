//! Independent component selections for the provider's existing typed conformance fixtures.
use super::tables_fake::Cell;
use super::{conformance, contract, relations};

use ryo_language::Relation;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::{
    numbered::interface::NumberedServicePort as _,
    syntax_tree::interface::SyntaxTreeServicePort,
    syntax_tree_factory::interface::SyntaxTreeFactoryServicePort as _,
    syntax_tree_provider::interface::{
        SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
    },
    tree_consumer::interface::{TreeConsumerServicePort, TreeWalkServicePort},
};
use ryo_language::{Count, walk::concepts::syntax_tree::schema::NodeLookup};
use ryo_language::{TokenDemand, connection::errors::WalkError};
use ryo_replay::rows::{CapturedPath, PathQuery, RowOracle, RowProvider};
use ryo_replay::{Capture, OracleChecks, Preparation, RecordingKit, ReplayCase};
use ryo_replay::{ComponentKit, Counterexample, OperationId, ReplayError, Suite};
use std::collections::BTreeSet;
use std::path::Path;

/// Compose the real provider and use its conformance row decoder for one requested relation.
#[derive(Default)]
pub(crate) struct Provider;
impl Provider {
    /// Bind the language to the replay recorder.
    pub(crate) fn open(
        _family: Self,
        kit: ComponentKit,
    ) -> Result<LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>, ReplayError>
    {
        contract::provider(kit).map_err(|error| ReplayError::new(error.to_string()))
    }
}
impl RowOracle for Provider {
    type Selection = Relation;
    type Cell = Cell;
    fn expected(selection: Relation, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        let mut rows = relations::catalog_fixtures()
            .into_iter()
            .find(|fixture| {
                fixture.relation == selection
                    && file.is_none_or(|path| Path::new(path).starts_with(fixture.folder))
            })
            .map(|fixture| fixture.expected.reading.rows)
            .ok_or_else(|| ReplayError::new("missing relation oracle"))?;
        if let Some(file) = file {
            if rows
                .iter()
                .any(|row| !row.iter().any(|cell| matches!(cell, Cell::File(_))))
            {
                return Err(ReplayError::new(
                    "a grouped reference row is missing its fixture file",
                ));
            }
            rows.retain(|row| {
                row.iter()
                    .any(|cell| matches!(cell, Cell::File(path) if path == file))
            });
        }
        Ok(rows)
    }
}
impl<W: WalkEngineServicePort, P: LinkedServicePort> RowProvider<LanguageConnection<W, P>>
    for Provider
{
    fn read(
        port: &LanguageConnection<W, P>,
        selection: Relation,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        conformance::read_relation_file(port, selection, shown, bytes, &mut BTreeSet::new())
            .map(|reading| reading.rows)
            .map_err(ReplayError::new)
    }
}

/// Exercise complete and narrow relation projections independently.
fn register_oxc(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        NodeRows as SyntaxTree at "ryo_typescript::outbound::syntax::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter.write_nodes" => ("oxc.write_nodes", "syntax_tree", "input.ts"),
        ProjectionRows as SyntaxTree at "ryo_typescript::outbound::syntax::adapters::oxc_parser::passes::projection::SyntaxOxcWriterReader.project_tokens" => ("oxc.project_tokens", "syntax_tree", "input.ts"),
        FlowEdge at "ryo_typescript::outbound::syntax::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter.analyze" => ("oxc.analyze", "flow_edge", "input.ts"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        FlowEdge at "ryo_typescript::outbound::syntax::adapters::oxc_parser::passes::flow::SyntaxOxcPassReader.project_graph" => ("oxc.project_graph", "flow_edge", "input.ts"),
        PatternParse at "ryo_typescript::outbound::syntax::adapters::oxc_parser::passes::patterns::SyntaxOxcPassReader.pattern_facts" => ("oxc.pattern_facts", "pattern_parse", "input.ts"),
        BindingIndex as BindingUse at "ryo_typescript::domain::bindings::service::BindingsService.indexed" => ("bindings.indexed", "binding_use", "input.ts"),
        BindingRead at "ryo_typescript::outbound::syntax::adapters::oxc_parser::passes::semantics::SyntaxOxcPassReader.semantic_facts" => ("oxc.semantic_facts", "binding_read", "input.ts"),
        OperatorField as SyntaxChild at "ryo_typescript::domain::field_placing::service::OperatorFinder.operator_of" => ("fields.operator_of", "syntax_child", "input.ts"),
        TypeParameterField as SyntaxChild at "ryo_typescript::domain::field_holding::service::FieldHoldingService.type_parameter" => ("fields.type_parameter", "syntax_child", "input.ts"),
        InvocationField as SyntaxChild at "ryo_typescript::domain::numbered_fields::service::NumberedFieldsService.invocation" => ("fields.invocation", "invocation", "input.ts.capture", "invocation/input.ts"),
        SyntaxChild at "ryo_typescript::outbound::syntax::adapters::oxc_parser::passes::writer::SyntaxOxcWriterReader.classify" => ("oxc.classify", "syntax_child", "input.ts"),
    );
    Ok(())
}

/// Register each independently selectable fixture with the verified replay suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let root = Path::new(manifest_dir).join("tests/fixtures/relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<LiveParse>(root.join("syntax_tree/case.toml"))?;
    register_manifests(&mut suite)?;
    suite.run_with::<CapturedPath<ProjectRole, _>, _>(
        Path::new(manifest_dir).join("tests/fixtures/paths/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    register_grammar(&mut suite, manifest_dir)?;
    ryo_replay::note_read_case!(
        suite,
        root,
        Provider,
        "ryo_typescript::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in",
        "static_import/input.ts",
        "note.bin",
        ryo_provider_fixtures::collect,
        |out| out.partials().is_empty()
            && out.rows().len() == 1
            && out.rows().get(&Relation::AnalyzedSource) == Some(&vec![vec![0_u64]]),
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.ts",
        "ryo_typescript::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.write"
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.ts",
        "notes.extract",
        "ryo_typescript::domain::fact_notes::service::FactNotesService.noted"
    );
    register_oxc(&mut suite, &root)?;
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        VueComment as Comment at "ryo_typescript::outbound::embedded::adapters::vue::adapter::EmbeddedVueAdapter.blocks" => ("embedded.vue", "embedded", "input.vue"),
        SvelteComment as Comment at "ryo_typescript::outbound::embedded::adapters::svelte::adapter::EmbeddedSvelteAdapter.blocks" => ("embedded.svelte", "embedded", "input.svelte"),
        CommentTs as Comment at "ryo_typescript::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.ts"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        CommentTs as Comment at "ryo_typescript::outbound::syntax::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter.read" => ("syntax.read", "comment", "input.ts"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        CommentTs as Comment at "typescript.walk.syntax" => ("walk.syntax", "comment", "input.ts"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        CommentTs as Comment at "typescript.walk.finished" => ("walk.finished", "comment", "input.ts"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SourceLocation => ("fill.source_location", "source_location", "input.ts"),
        Annotates => ("fill.annotates", "annotates", "input.ts"),
        Assigns => ("fill.assigns", "assigns", "input.ts"),
        BindingRead => ("fill.binding_read", "binding_read", "input.ts"),
        BindingUse => ("fill.binding_use", "binding_use", "input.ts"),
        CallArgument => ("fill.call_argument", "call_argument", "input.ts"),
        Decorates => ("fill.decorates", "decorates", "input.ts"),
        Defines => ("fill.defines", "defines", "input.ts"),
        Directive => ("fill.directive", "directive", "input.ts"),
        ExpressionShape => ("fill.expression_shape", "expression_shape", "input.ts"),
        FlowEdge => ("fill.flow_edge", "flow_edge", "input.ts"),
        FlowMember => ("fill.flow_member", "flow_member", "input.ts"),
        FlowStep => ("fill.flow_step", "flow_step", "input.ts"),
        Function => ("fill.function", "function", "input.tsx"),
        Inherits => ("fill.inherits", "inherits", "input.ts"),
        NumericLiteral => ("fill.numeric_literal", "numeric_literal", "input.ts"),
        Parameter => ("fill.parameter", "parameter", "input.ts"),
        PatternChild => ("fill.pattern_child", "pattern_child", "input.ts"),
        PatternParse => ("fill.pattern_parse", "pattern_parse", "input.ts"),
        PatternSyntax => ("fill.pattern_syntax", "pattern_syntax", "input.ts"),
        Reference => ("fill.reference", "reference", "input.ts"),
        Resolves => ("fill.resolves", "resolves", "input.ts"),
        Scope => ("fill.scope", "scope", "input.ts"),
        StaticCall => ("fill.static_call", "static_call", "input.ts"),
        StaticImport => ("fill.static_import", "static_import", "input.ts"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.ts"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.ts"),
        Visibility => ("fill.visibility", "visibility", "input.ts"),
        CommentJs as Comment => ("fill.comment.js", "comment", "input.js"),
        CommentMts as Comment => ("fill.comment.mts", "comment", "input.mts"),
        CommentTs as Comment => ("fill.comment.ts", "comment", "input.ts"),
        CompilerFeatureCjs as CompilerFeature => ("fill.compiler_feature.cjs", "compiler_feature", "input.cjs"),
        CompilerFeatureJs as CompilerFeature => ("fill.compiler_feature.js", "compiler_feature", "input.js"),
        CompilerFeatureJsx as CompilerFeature => ("fill.compiler_feature.jsx", "compiler_feature", "input.jsx"),
        CompilerFeatureMjs as CompilerFeature => ("fill.compiler_feature.mjs", "compiler_feature", "input.mjs"),
        CompilerFeatureTs as CompilerFeature => ("fill.compiler_feature.ts", "compiler_feature", "input.ts"),
        FlowBlockJs as FlowBlock => ("fill.flow_block.js", "flow_block", "input.js"),
        FlowBlockTs as FlowBlock => ("fill.flow_block.ts", "flow_block", "input.ts"),
    );
    register_writers(&mut suite, &root)?;
    ryo_replay::row_cases!(suite,root,Provider,Relation;
    FlowMember at "ryo_typescript::domain::buffers::service::BuffersService.reset_after_file" => ("worker.reset.flow", "flow_member", "input.ts"),
    StringLiteral at "ryo_typescript::domain::buffers::service::BuffersService.reset_after_file" => ("worker.reset","string_literal","input.ts"),
    );
    suite.finish()
}

/// The project reader decides whether an explicit path is source or configuration.
struct ProjectRole;
impl<W: WalkEngineServicePort, P: LinkedServicePort> PathQuery<LanguageConnection<W, P>>
    for ProjectRole
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("project.primary_role");
    const POINT: &'static str =
        "ryo_typescript::inbound::use_cases::project::use_case::ProjectContract.primary_role";
    const REFERENCE: &'static str = "primary.txt";
    fn classify(port: &LanguageConnection<W, P>, path: &str) -> &'static str {
        match port
            .as_ref()
            .project
            .as_ref()
            .primary_role(SourcePath::from(path))
        {
            PrimaryFileRole::Configuration => "configuration",
            PrimaryFileRole::Source => "source",
        }
    }
}

/// Register one independently selected run per project manifest item.
fn register_manifests(suite: &mut Suite) -> Result<(), ReplayError> {
    ryo_replay::manifest_cases!(
        suite, Provider, conformance::CollectedProject,
        conformance::load_replay_manifest, conformance::replay_manifest;
        AnalyzedSource, "analyzed_source", "workspace",
            "ryo_typescript::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem.read";
        FilePackage, "file_package", "workspace",
            "ryo_typescript::domain::manifests::collections::manifests::file_package::item::FilePackageItem.read";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-manifest",
            "ryo_typescript::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem.read";
        PackageDependency, "package_dependency", "workspace",
            "ryo_typescript::domain::packages::service::PackageAssembler.assembled" as "packages.assemble";
        PackageDependency, "package_dependency", "workspace",
            "ryo_typescript::domain::catalogs::service::CatalogsService.resolved" as "catalogs.resolve";
        PackageDependency, "one-package", "one-package",
            "ryo_typescript::domain::requirements::service::RequirementsService.requirement" as "requirements.read";
        PackageDependency, "package_dependency", "workspace",
            "ryo_typescript::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem.read";
        SourceDependency, "source_dependency", "workspace",
            "ryo_typescript::domain::manifests::service::ManifestsService.links_demand" as "manifests.links_demand";
        SourceDependency, "source_dependency", "workspace",
            "ryo_typescript::domain::links::service::LinksService.linked" as "links.resolve";
        SourceDependency, "one-source", "one-source",
            "ryo_typescript::domain::specifiers::service::SpecifiersService.normalized" as "specifiers.normalize";
        SourceDependency, "source_dependency", "workspace",
            "ryo_typescript::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem.read";
        WorkspaceMember, "workspace_member", "workspace",
            "ryo_typescript::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem.read";
        PackageDependency, "npm-valid", "npm-valid",
            "ryo_typescript::outbound::manifest_reading::adapters::npm::adapter::ManifestReadingNpmAdapter.declared" as "parser.npm.valid";
        ManifestDiagnostic, "npm-invalid", "npm-invalid",
            "ryo_typescript::outbound::manifest_reading::adapters::npm::adapter::ManifestReadingNpmAdapter.declared" as "parser.npm.invalid";
        PackageDependency, "bun-valid", "bun-valid",
            "ryo_typescript::outbound::manifest_reading::adapters::bun::adapter::ManifestReadingBunAdapter.declared" as "parser.bun.valid";
        ManifestDiagnostic, "bun-invalid", "bun-invalid",
            "ryo_typescript::outbound::manifest_reading::adapters::bun::adapter::ManifestReadingBunAdapter.declared" as "parser.bun.invalid";
        PackageDependency, "pnpm-valid", "pnpm-valid",
            "ryo_typescript::outbound::manifest_reading::adapters::pnpm::adapter::ManifestReadingPnpmAdapter.declared" as "parser.pnpm.valid";
        ManifestDiagnostic, "pnpm-invalid", "pnpm-invalid",
            "ryo_typescript::outbound::manifest_reading::adapters::pnpm::adapter::ManifestReadingPnpmAdapter.declared" as "parser.pnpm.invalid";
        SourceDependency, "tsconfig-valid", "tsconfig-valid",
            "ryo_typescript::outbound::manifest_reading::adapters::tsconfig::adapter::ManifestReadingTsconfigAdapter.declared" as "parser.tsconfig.valid";
        ManifestDiagnostic, "tsconfig-invalid", "tsconfig-invalid",
            "ryo_typescript::outbound::manifest_reading::adapters::tsconfig::adapter::ManifestReadingTsconfigAdapter.declared" as "parser.tsconfig.invalid";
    );
    Ok(())
}

/// Select the production batch inside each relation item.
fn register_writers(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    // The @a.b() target on line 8 is assembled once. Its decoded text is
    // pinned in expected.rs, independently of the symbol assigned by this run.
    ryo_replay::row_cases!(suite,root,Provider,Relation;
        Selection as Decorates at "ryo_typescript::domain::word_assembly::service::WordAssemblyService.selection" => ("words.selection", "decorates", "input.ts"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        StaticImport at "ryo_typescript::domain::imports::service::ImportsService.static_import_rows" => ("rows.static_import", "static_import", "input.ts"),
        CallArgument at "ryo_typescript::domain::call_argument_reader::service::CallArgumentReaderService.call_argument_rows" => ("rows.call_argument", "call_argument", "input.ts"),
        Decorates at "ryo_typescript::domain::decorations::service::DecorationsService.decorates_rows" => ("rows.decorates", "decorates", "input.ts"),
        Visibility at "ryo_typescript::domain::visibilities::service::VisibilitiesService.visibility_rows" => ("rows.visibility", "visibility", "input.ts"),
        Directive at "ryo_typescript::domain::prologues::service::ProloguesService.directive_rows" => ("rows.directive", "directive", "input.ts"),
        Resolves at "ryo_typescript::domain::resolutions::service::ResolutionsService.resolves_rows" => ("rows.resolves", "resolves", "input.ts"),
        ExpressionShape at "ryo_typescript::domain::expression_shapes::service::ExpressionShapesService.expression_shape_rows" => ("rows.expression_shape", "expression_shape", "input.ts"),
        PatternChild at "ryo_typescript::domain::patterns::service::PatternsService.pattern_child_rows" => ("rows.pattern_child", "pattern_child", "input.ts"),
        PatternSyntax at "ryo_typescript::domain::patterns::service::PatternsService.pattern_syntax_rows" => ("rows.pattern_syntax", "pattern_syntax", "input.ts"),
        PatternParse at "ryo_typescript::domain::patterns::service::PatternsService.pattern_parse_rows" => ("rows.pattern_parse", "pattern_parse", "input.ts"),
        SyntaxError at "ryo_typescript::domain::file_view::service::DiagnosticWriter.syntax_error_rows" => ("rows.syntax_error", "syntax_error", "input.ts"),
        NumericLiteral at "ryo_typescript::domain::syntax_reading::service::NumericWriter.numeric_literal_rows" => ("rows.numeric_literal", "numeric_literal", "input.ts"),
        SourceLocation at "ryo_typescript::domain::model::service::LineIndexer.line_starts" => ("model.line_starts", "source_location", "input.ts"),
        Scope at "ryo_typescript::domain::scopes::service::ScopeWriter.scope_rows" => ("rows.scope", "scope", "input.ts"),
        Function at "ryo_typescript::domain::scopes::service::ScopeWriter.function_rows" => ("rows.function", "function", "input.tsx"),
        Parameter at "ryo_typescript::domain::name_facts::service::NameWriter.parameter_rows" => ("rows.parameter", "parameter", "input.ts"),
        Annotates at "ryo_typescript::domain::name_facts::service::NameWriter.annotates_rows" => ("rows.annotates", "annotates", "input.ts"),
        Inherits at "ryo_typescript::domain::name_facts::service::NameWriter.inherits_rows" => ("rows.inherits", "inherits", "input.ts"),
    );
    Ok(())
}

/// Select path recognition and ordered kind and field names through the linked walk.
fn register_grammar(suite: &mut Suite, manifest_dir: &str) -> Result<(), ReplayError> {
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "typescript",
        "ryo_typescript::domain::syntax::service::kind_names",
    );
    ryo_replay::vocabulary_case!(fields;
        suite,
        Path::new(manifest_dir).join("tests/fixtures/field_names/case.toml"),
        Provider,
        "typescript",
        "ryo_typescript::domain::fields::service::OrderedFields.names",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_typescript::domain::language::service::LanguageService.recognizes",
    );
    Ok(())
}

impl<Owner: ?Sized> Counterexample<Owner> for Cell {
    fn change(&mut self) -> Result<(), ReplayError> {
        if let Self::Node(id) = self {
            *id ^= 1;
        } else {
            *self = Self::Node(0);
        }
        Ok(())
    }
}

/// Compare the production spans against the independent syntax relation.
struct LiveParse;
#[derive(Default)]
/// Ordered source ranges of the file and its direct children.
struct ProductionSpans(Vec<(u32, u32)>);
/// One file borrow from the production parser.
struct ReadSpans<'a, T>(&'a mut ProductionSpans, &'a T);
impl TreeConsumerServicePort for ProductionSpans {
    fn begin_file(&mut self) {
        self.0.clear();
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a> = ReadSpans<'a, T>;
}
impl<'a, T> From<(&'a mut ProductionSpans, &'a T)> for ReadSpans<'a, T> {
    fn from((output, tree): (&'a mut ProductionSpans, &'a T)) -> Self {
        Self(output, tree)
    }
}
impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ReadSpans<'_, T> {
    fn walk(&mut self) -> Result<(), WalkError> {
        let tree = self.1;
        if !tree.diagnostics().is_empty() {
            return Err(WalkError::Rejected);
        }
        let extent = tree.span(tree.root());
        self.0.0.push((extent.start.into(), extent.end.into()));
        for index in 0..tree.child_count(tree.root()).0 {
            let NodeLookup::Found(child) = tree.child(tree.root(), Count(index)) else {
                return Err(WalkError::Library);
            };
            let span = tree.span(child);
            self.0.0.push((span.start.into(), span.end.into()));
        }
        Ok(())
    }
}
/// Open one worker session and collect the top-level ranges.
fn read_spans<P>(parser: &P, source: &[u8]) -> Result<Vec<(u32, u32)>, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = parser.storage();
    let mut spans = ProductionSpans::default();
    spans.begin_file();
    P::Session::from((parser, &mut spans, &mut storage)).open_tree(
        "input.ts".into(),
        source,
        TokenDemand::NodesOnly,
    )?;
    Ok(spans.0)
}
impl ReplayCase<RecordingKit> for LiveParse {
    const OPERATION: OperationId = OperationId::new("oxc.open_tree");
    type Prepared = (Vec<u8>, RecordingKit);
    type Expected = Vec<(u32, u32)>;
    type Output<'a> = Result<Self::Expected, ReplayError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = capture.file("input.ts")?;
        if !source.is_ascii()
            || capture.file("expected.rs")?
                != include_bytes!("../fixtures/relations/syntax_tree/expected.rs")
        {
            return Err(ReplayError::new("invalid syntax reference"));
        }
        let mut lines = vec![0];
        for (index, byte) in source.iter().enumerate() {
            if *byte == b'\n' {
                lines.push(
                    u32::try_from(index + 1)
                        .map_err(|_overflow| ReplayError::new("source too long"))?,
                );
            }
        }
        let offset = |line: u32, column: u32| {
            usize::try_from(line - 1)
                .ok()
                .and_then(|index| lines.get(index))
                .map(|start| start + column - 1)
                .ok_or_else(|| ReplayError::new("invalid reference position"))
        };
        let mut expected = Vec::new();
        let mut next = 0;
        for row in Provider::expected(Relation::SyntaxTree, None)? {
            let [_, _, Cell::Name(text), _, Cell::Span(start, end)] = row.as_slice() else {
                return Err(ReplayError::new("invalid syntax row"));
            };
            if text.is_empty() {
                let start = offset(start.line, start.column)?;
                let end = offset(end.line, end.column)?;
                if start >= next {
                    if !expected.is_empty() {
                        next = end;
                    }
                    expected.push((start, end));
                }
            }
        }
        if expected.len() < 2 {
            return Err(ReplayError::new("missing top-level syntax"));
        }
        Ok(Preparation {
            prepared: (source.to_vec(), kit),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let port = contract::provider(state.1.at_point(
            "ryo_typescript::outbound::syntax_tree::adapters::oxc_parser::adapter.parse",
        ))
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let worker = port
            .as_ref()
            .walk
            .try_worker()
            .map_err(|error| ReplayError::new(format!("{error:?}")))?;
        read_spans(&worker.syntax_tree(), &state.0)
            .map_err(|error| ReplayError::new(format!("{error:?}")))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "production-spans",
            actual.and_then(|ranges| {
                if ranges == *expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, saw {ranges:?}"
                    )))
                }
            }),
        );
    }
}
