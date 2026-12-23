//! Independent component selections for the provider's existing typed conformance fixtures.
use super::contract::{self, Cell, Reading};
use super::{conformance, relations};
use crate::support::contract::FixtureLanguage;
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
        FixtureLanguage::linked(kit).map_err(|error| ReplayError::new(error.to_string()))
    }
}
impl RowOracle for Provider {
    type Selection = Relation;
    type Cell = Cell;
    fn expected(selection: Relation, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if let Some(shown) = file {
            return match (selection, shown) {
                (Relation::Defines, "extern_crate/input.rs") => {
                    checked_rows(selection, relations::extern_crate_expected().reading)
                }
                _ => Err(ReplayError::new("missing grouped Rust relation oracle")),
            };
        }
        let fixture = relations::catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == selection)
            .ok_or_else(|| ReplayError::new("missing relation oracle"))?;
        checked_rows(selection, fixture.expected.reading)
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
        let reading =
            conformance::read_catalog_fixture(port, selection, shown, bytes, &mut BTreeSet::new())
                .map_err(ReplayError::new)?;
        checked_rows(selection, reading)
    }
}

/// Provider-owned named relations have a separate dispatch path from the catalog.
#[derive(Clone, Copy, Default)]
enum Named {
    /// The declared `mention` extension.
    #[default]
    Mention,
}

impl Named {
    /// Bind the language to the replay recorder.
    fn open(
        _family: Self,
        kit: ComponentKit,
    ) -> Result<LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>, ReplayError>
    {
        FixtureLanguage::linked(kit).map_err(|error| ReplayError::new(error.to_string()))
    }
}
impl RowOracle for Named {
    type Selection = Self;
    type Cell = Cell;

    fn expected(Self::Mention: Self, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if file.is_some() {
            return Err(ReplayError::new("named rows use a single file"));
        }
        Ok(relations::mention_expected().reading.rows)
    }
}
impl<W: WalkEngineServicePort, P: LinkedServicePort> RowProvider<LanguageConnection<W, P>>
    for Named
{
    fn read(
        port: &LanguageConnection<W, P>,
        Self::Mention: Self,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        conformance::read_mention_fixture(port, shown, bytes).map_err(ReplayError::new)
    }
}

/// Register each independently selectable fixture with the verified replay suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let root = Path::new(manifest_dir).join("tests/fixtures/relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<LiveParse>(root.join("syntax_tree/case.toml"))?;
    ryo_replay::row_cases!(suite, root, Named, Named;
        Mention at "ryo_rust::domain::mention::service::MentionService.fill" => ("named.mention", "mention", "input.rs"),
    );
    register_manifests(&mut suite)?;
    let paths = Path::new(manifest_dir).join("tests/fixtures/paths/case.toml");
    suite.run_with::<CapturedPath<ManifestRole, _>, _>(
        &paths,
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedPath<ProjectRole, _>, _>(
        paths,
        ryo_replay::rows::bind(Provider::open),
    )?;
    register_grammar(&mut suite, manifest_dir)?;
    ryo_replay::note_read_case!(
        suite,
        root,
        Provider,
        "ryo_rust::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in",
        "src/lib.rs",
        "truncated.bin",
        ryo_provider_fixtures::collect,
        |out| out.rows().is_empty() && out.partials().is_empty(),
        "Cargo.toml",
    );
    // One incomplete note stops linking after the first batch. Any later spread would be
    // another scheduler dispatch and invalidate the recorded clock.
    ryo_replay::note_read_case!(@select
        suite,
        root,
        Provider,
        "project.schedule",
        "ryo_rust::outbound::job_scheduling::adapters::rayon::adapter::JobSchedulingRayonAdapter.run",
        "src/lib.rs",
        "truncated.bin",
        ryo_provider_fixtures::collect,
        |out| out.rows().is_empty() && out.partials().is_empty(),
        "Cargo.toml",
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.rs",
        "ryo_rust::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.write"
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.rs",
        "notes.extract",
        "ryo_rust::domain::fact_extraction::service::NoteExtractor.note_of"
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SemanticSyntax at "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::passes::arguments::RustPassesReader.expand_arguments" => ("ra.expand_arguments", "semantic_syntax", "input.rs"),
        SyntaxTree at "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::passes::writer::RustPassesReader.stream_file" => ("ra.stream_file", "syntax_tree", "input.rs"),
        SyntaxChild at "ryo_rust::domain::fields::service::FieldClassifier.classify" => ("fields.classify", "syntax_child", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_rust::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::adapter::SyntaxRaApSyntaxAdapter.read" => ("syntax.read", "comment", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "rust.walk.syntax" => ("walk.syntax", "comment", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_rust::domain::file_view::service::FileViewService.fill_relation" => ("file_view.fill_relation", "comment", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        ExpressionShape at "ryo_rust::domain::rust_shapes::service::RustShapesService.prepare" => ("shapes.prepare", "expression_shape", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SourceLocation => ("fill.source_location", "source_location", "input.rs"),
        Annotates => ("fill.annotates", "annotates", "input.rs"),
        Assigns => ("fill.assigns", "assigns", "input.rs"),
        AttributePath => ("fill.attribute_path", "attribute_path", "input.rs"),
        CallArgument => ("fill.call_argument", "call_argument", "input.rs"),
        Comment => ("fill.comment", "comment", "input.rs"),
        Decorates => ("fill.decorates", "decorates", "input.rs"),
        Defines => ("fill.defines", "defines", "input.rs"),
        ExpressionShape => ("fill.expression_shape", "expression_shape", "input.rs"),
        Function => ("fill.function", "function", "input.rs"),
        Inherits => ("fill.inherits", "inherits", "input.rs"),
        NumericLiteral => ("fill.numeric_literal", "numeric_literal", "input.rs"),
        Parameter => ("fill.parameter", "parameter", "input.rs"),
        Reference => ("fill.reference", "reference", "input.rs"),
        Resolves => ("fill.resolves", "resolves", "input.rs"),
        Scope => ("fill.scope", "scope", "input.rs"),
        StaticCall => ("fill.static_call", "static_call", "input.rs"),
        StaticImport => ("fill.static_import", "static_import", "input.rs"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.rs"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.rs"),
        Visibility => ("fill.visibility", "visibility", "input.rs"),
    );
    register_writers(&mut suite, &root)?;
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
        "ryo_rust::inbound::use_cases::project::use_case::ProjectContract.primary_role";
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
        suite, Provider, conformance::LoadedManifestCase,
        conformance::load_replay_manifest, conformance::replay_manifest;
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::rust_targets::service::TargetBatch.visit_roots" as "rust_targets.visit_roots";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::dependencies::service::DependencyBatch.visit_externs" as "dependencies.visit_externs";
        WorkspaceMember, "workspace_member", "packages",
            "ryo_rust::domain::link_state::service::LinkStateService.located_of" as "link_state.locate";
        PackageDependency, "package_dependency", "packages",
            "ryo_rust::domain::conditions::service::ConditionsService.pending" as "conditions.pending";
        WorkspaceMember, "workspace_member", "packages",
            "ryo_rust::domain::workspaces::service::WorkspaceInputs.candidates" as "workspaces.candidates";
        AnalyzedSource, "analyzed_source", "packages",
            "ryo_rust::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem.read";
        FilePackage, "file_package", "packages",
            "ryo_rust::domain::manifests::collections::manifests::file_package::item::FilePackageItem.read";
        SourceDependency, "single-crate-tree", "single-crate",
            "ryo_rust::domain::module_tree::service::TreeBuilder.tree" as "module_tree.draw";
        AnalyzedSource, "missing-module-facts", "missing-module",
            "ryo_rust::domain::fact_notes::service::FactNotesService.facts_of" as "fact_notes.restore";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::paths::service::PathsService.supply_of" as "paths.supply";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::paths::service::PathsService.linking_of" as "paths.linking";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::package_index::service::PackageIndexBuilder.build" as "package_index.build";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-manifest",
            "ryo_rust::domain::packages::service::PackageReader.read" as "packages.read";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::links::service::LinkMerger.merged" as "links.merge";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem.read";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-manifest",
            "ryo_rust::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem.read";
        PackageDependency, "package_dependency", "packages",
            "ryo_rust::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem.read";
        WorkspaceMember, "workspace_member", "packages",
            "ryo_rust::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem.read";
        PackageDependency, "toml-valid", "toml-valid",
            "ryo_rust::outbound::manifest::adapters::toml::adapter::ManifestTomlAdapter.read" as "parser.toml.valid";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-manifest",
            "ryo_rust::outbound::manifest::adapters::toml::adapter::ManifestTomlAdapter.read" as "parser.toml.invalid";
        PackageDependency, "package_dependency", "packages",
            "ryo_rust::outbound::conditions::adapters::cargo_platform::adapter::ConditionsCargoPlatformAdapter.show" as "project.platform";
        WorkspaceMember, "glob-members", "glob",
            "ryo_rust::outbound::pattern_matching::adapters::globset::adapter::PatternMatchingGlobsetAdapter.match_batch" as "project.match_batch";
        ManifestDiagnostic, "missing-member", "missing-member",
            "ryo_rust::outbound::repository::adapters::native::adapter::RepositoryNativeAdapter.text" as "project.repository_text";
    );
    Ok(())
}

/// Select each file writer independently of the provider item that requests it.
fn register_writers(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        ExternCrate as Defines at "ryo_rust::domain::refinements::service::RefinementsService.refinement_name" => ("refinements.name", "extern_crate", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Inherits at "ryo_rust::domain::implementations::service::ImplementationNames.index" => ("implementations.index", "inherits", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Reference at "ryo_rust::domain::references::service::ReferenceWriter.reference_rows" => ("rows.reference", "reference", "input.rs"),
        StaticCall at "ryo_rust::domain::references::service::ReferenceWriter.static_call_rows" => ("rows.static_call", "static_call", "input.rs"),
        CallArgument at "ryo_rust::domain::references::service::ReferenceWriter.call_argument_rows" => ("rows.call_argument", "call_argument", "input.rs"),
        Decorates at "ryo_rust::domain::references::service::ReferenceWriter.decorates_rows" => ("rows.decorates", "decorates", "input.rs"),
        Comment at "ryo_rust::domain::syntax_rows::service::SyntaxRowsService.comment_rows" => ("rows.comment", "comment", "input.rs"),
        SyntaxError at "ryo_rust::domain::syntax_rows::service::SyntaxRowsService.syntax_error_rows" => ("rows.syntax_error", "syntax_error", "input.rs"),
        AttributePath at "ryo_rust::domain::attribute_paths::service::AttributePathsService.attribute_path_rows" => ("rows.attribute_path", "attribute_path", "input.rs"),
        Visibility at "ryo_rust::domain::visibilities::service::VisibilitiesService.visibility_rows" => ("rows.visibility", "visibility", "input.rs"),
        StaticImport at "ryo_rust::domain::imports::service::ImportsService.static_import_rows" => ("rows.static_import", "static_import", "input.rs"),
        Resolves at "ryo_rust::domain::resolutions::service::ResolutionsService.resolves_rows" => ("rows.resolves", "resolves", "input.rs"),
        NumericLiteral at "ryo_rust::domain::numeric_literals::service::NumberWriter.numeric_literal_rows" => ("rows.numeric_literal", "numeric_literal", "input.rs"),
        StringLiteral at "ryo_rust::domain::string_literals::service::StringLiteralsService.string_literal_rows" => ("rows.string_literal", "string_literal", "input.rs"),
        Scope at "ryo_rust::domain::scopes::service::ScopeWriter.scope_rows" => ("rows.scope", "scope", "input.rs"),
        Function at "ryo_rust::domain::scopes::service::ScopeWriter.function_rows" => ("rows.function", "function", "input.rs"),
        Parameter at "ryo_rust::domain::bindings::service::BindingWriter.parameter_rows" => ("rows.parameter", "parameter", "input.rs"),
        Annotates at "ryo_rust::domain::bindings::service::BindingWriter.annotates_rows" => ("rows.annotates", "annotates", "input.rs"),
        Assigns at "ryo_rust::domain::bindings::service::BindingWriter.assigns_rows" => ("rows.assigns", "assigns", "input.rs"),
        Defines at "ryo_rust::domain::declarations::service::DeclarationWriter.defines_rows" => ("rows.defines", "defines", "input.rs"),
        Inherits at "ryo_rust::domain::declarations::service::DeclarationWriter.inherits_rows" => ("rows.inherits", "inherits", "input.rs"),
        SourceLocation at "ryo_rust::domain::model::service::RustLineIndex.line_starts" => ("model.line_starts", "source_location", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Function at "ryo_rust::domain::rust_columns::service::RustColumnsService.first_token" => ("rust_columns.first_token", "function", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        AttributePath at "ryo_rust::domain::spelling::service::SpellingService.end_name" => ("spelling.end_name", "attribute_path", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SourceLocation at "ryo_rust::domain::buffers::service::BuffersService.reset_after_file" => ("worker.reset", "source_location", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Visibility at "ryo_rust::domain::navigation::service::NavigationService.stage_collapsed" => ("navigation.collapse", "visibility", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        ExpressionShape at "ryo_rust::domain::structural_keys::service::StructuralKeysService.build" => ("structural_keys.build", "expression_shape", "input.rs"),
    );
    Ok(())
}

/// Select path recognition and ordered kind names through the linked walk.
fn register_grammar(suite: &mut Suite, manifest_dir: &str) -> Result<(), ReplayError> {
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "rust",
        "ryo_rust::domain::syntax::service::kind_names",
    );
    ryo_replay::vocabulary_case!(fields;
        suite,
        Path::new(manifest_dir).join("tests/fixtures/field_names/case.toml"),
        Provider,
        "rust",
        "ryo_rust::domain::labels::service::OrderedLabels.names",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_rust::domain::language::service::LanguageService.recognizes",
    );
    Ok(())
}
/// The nested manifest reader runs through the same project request.
struct ManifestRole;
impl<W: WalkEngineServicePort, P: LinkedServicePort> PathQuery<LanguageConnection<W, P>>
    for ManifestRole
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("manifests.primary_role");
    const POINT: &'static str =
        "ryo_rust::domain::manifests::service::ManifestsService.primary_role";
    const REFERENCE: &'static str = "primary.txt";
    fn classify(port: &LanguageConnection<W, P>, path: &str) -> &'static str {
        ProjectRole::classify(port, path)
    }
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

/// Keep the fill extent in the contract even when the selected columns yield no rows.
fn checked_rows(selection: Relation, reading: Reading) -> Result<Vec<Vec<Cell>>, ReplayError> {
    if contract::matches_answer(selection, reading.answer.as_ref()) {
        Ok(reading.rows)
    } else {
        Err(ReplayError::new(format!(
            "unexpected fill for {selection:?}: {:?}",
            reading.answer
        )))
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
        "input.rs".into(),
        source,
        TokenDemand::NodesOnly,
    )?;
    Ok(spans.0)
}
impl ReplayCase<RecordingKit> for LiveParse {
    const OPERATION: OperationId = OperationId::new("ra.open_tree");
    type Prepared = (Vec<u8>, RecordingKit);
    type Expected = Vec<(u32, u32)>;
    type Output<'a> = Result<Self::Expected, ReplayError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = capture.file("input.rs")?;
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
        let port =
            contract::provider(state.1.at_point(
                "ryo_rust::outbound::syntax_tree::adapters::ra_ap_syntax::adapter.parse",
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
