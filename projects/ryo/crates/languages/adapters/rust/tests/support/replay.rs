//! Independent component selections for the provider's existing typed conformance fixtures.
use super::{conformance::read_catalog_fixture, contract::Cell, relations::catalog_fixtures};
use ryo_language::Connected as _;
use ryo_language::Relation;
use ryo_replay::{ComponentKit, ReplayError, Suite, rows::RowProvider};
use std::{collections::BTreeSet, path::Path};

/// Compose the real provider and use its conformance row decoder for one requested relation.
pub(crate) struct Provider;
impl RowProvider for Provider {
    type Selection = Relation;
    type Port = crate::support::contract::FixtureLanguage<ComponentKit>;
    type Cell = Cell;
    fn open(kit: ComponentKit) -> Result<Self::Port, ReplayError> {
        crate::support::contract::FixtureLanguage::linked(kit)
            .map_err(|error| ReplayError::new(error.to_string()))
    }
    fn expected(selection: Relation, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if let Some(shown) = file {
            return match (selection, shown) {
                (Relation::Defines, "extern_crate/input.rs") => {
                    Ok(super::relations::extern_crate_expected().rows)
                }
                _ => Err(ReplayError::new("missing grouped Rust relation oracle")),
            };
        }
        catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == selection)
            .map(|fixture| fixture.expected.rows)
            .ok_or_else(|| ReplayError::new("missing relation oracle"))
    }
    fn read(
        port: &crate::support::contract::FixtureLanguage<ComponentKit>,
        selection: Relation,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        read_catalog_fixture(port, selection, shown, bytes, &mut BTreeSet::new())
            .map_err(ReplayError::new)
    }
}

/// Provider-owned named relations have a separate dispatch path from the catalog.
#[derive(Clone, Copy)]
enum Named {
    /// The declared `mention` extension.
    Mention,
}

impl RowProvider for Named {
    type Selection = Self;
    type Port = crate::support::contract::FixtureLanguage<ComponentKit>;
    type Cell = Cell;
    fn open(kit: ComponentKit) -> Result<Self::Port, ReplayError> {
        Provider::open(kit)
    }
    fn expected(Self::Mention: Self, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if file.is_some() {
            return Err(ReplayError::new("named rows use a single file"));
        }
        Ok(super::relations::mention_expected().rows)
    }
    fn read(
        port: &crate::support::contract::FixtureLanguage<ComponentKit>,
        Self::Mention: Self,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        super::conformance::read_mention_fixture(port, shown, bytes).map_err(ReplayError::new)
    }
}

/// Register each independently selectable fixture with the verified replay suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let root = Path::new(manifest_dir).join("tests/fixtures/relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    ryo_replay::row_cases!(suite, root, Named, Named;
        Mention at "ryo_rust::domain::mention::service::MentionService.fill" => ("named.mention", "mention", "input.rs"),
    );
    register_manifests(&mut suite)?;
    let paths = Path::new(manifest_dir).join("tests/fixtures/paths/case.toml");
    suite.run::<ryo_replay::rows::CapturedPath<ManifestRole>>(&paths)?;
    suite.run::<ryo_replay::rows::CapturedPath<ProjectRole>>(paths)?;
    register_grammar(&mut suite, manifest_dir)?;
    ryo_replay::note_read_case!(
        suite,
        root,
        Provider,
        "ryo_rust::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in",
        "src/lib.rs",
        "truncated.bin",
        super::tables_fake::Collect,
        |out| out.rows.is_empty() && out.partials.is_empty(),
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
        super::tables_fake::Collect,
        |out| out.rows.is_empty() && out.partials.is_empty(),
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
        SemanticSyntax at "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::arguments::service::RustPasses.expand_arguments" => ("ra.expand_arguments", "semantic_syntax", "input.rs"),
        SyntaxTree at "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::writer::service::RustPasses.stream_file" => ("ra.stream_file", "syntax_tree", "input.rs"),
        SyntaxChild at "ryo_rust::domain::fields::service::FieldClassifier.classify" => ("fields.classify", "syntax_child", "input.rs"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_rust::inbound::use_cases::walk::service::comment" => ("walk.comment", "comment", "input.rs"),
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
impl ryo_replay::rows::PathQuery for ProjectRole {
    type Provider = Provider;
    const OPERATION: ryo_replay::OperationId = ryo_replay::OperationId::new("project.primary_role");
    const POINT: &'static str =
        "ryo_rust::inbound::use_cases::project::use_case::ProjectContract.primary_role";
    const REFERENCE: &'static str = "primary.txt";
    fn classify(
        port: &crate::support::contract::FixtureLanguage<ComponentKit>,
        path: &str,
    ) -> &'static str {
        match port
            .project()
            .primary_role(ryo_language::SourcePath::from(path))
        {
            ryo_language::PrimaryFileRole::Configuration => "configuration",
            ryo_language::PrimaryFileRole::Source => "source",
        }
    }
}

/// Register one independently selected run per project manifest item.
fn register_manifests(suite: &mut Suite) -> Result<(), ReplayError> {
    ryo_replay::manifest_cases!(
        suite, Provider, super::conformance::LoadedManifestCase,
        super::conformance::load_replay_manifest, super::conformance::replay_manifest;
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::rust_targets::service::TargetBatch.visit_roots" as "rust_targets.visit_roots";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::dependencies::service::DependencyBatch.visit_externs" as "dependencies.visit_externs";
        WorkspaceMember, "workspace_member", "packages",
            "ryo_rust::domain::link_state::service::LinkStateService.located_of" as "link_state.locate";
        PackageDependency, "package_dependency", "packages",
            "ryo_rust::domain::conditions::service::PlatformBatch.resolve" as "conditions.resolve";
        WorkspaceMember, "workspace_member", "packages",
            "ryo_rust::domain::workspaces::service::WorkspaceInputs.candidates" as "workspaces.candidates";
        AnalyzedSource, "analyzed_source", "packages",
            "ryo_rust::domain::links::collections::links::analyzed_source::item::AnalyzedSourceItem.read";
        FilePackage, "file_package", "packages",
            "ryo_rust::domain::links::collections::links::file_package::item::FilePackageItem.read";
        SourceDependency, "single-crate-tree", "single-crate",
            "ryo_rust::domain::module_tree::service::TreeBuilder.tree" as "module_tree.draw";
        AnalyzedSource, "missing-module-facts", "missing-module",
            "ryo_rust::domain::fact_notes::service::FactNotesService.facts_of" as "fact_notes.restore";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::paths::service::ProjectSelector.supply_of" as "paths.supply";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::paths::service::ProjectSelector.linking_of" as "paths.linking";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::package_index::service::PackageIndexBuilder.build" as "package_index.build";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-manifest",
            "ryo_rust::domain::packages::service::PackageReader.read" as "packages.read";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::links::service::LinkMerger.merged" as "links.merge";
        SourceDependency, "source_dependency", "packages",
            "ryo_rust::domain::links::collections::links::source_dependency::item::SourceDependencyItem.read";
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
    Ok(())
}

/// Select path recognition and ordered kind names through the linked walk.
fn register_grammar(suite: &mut Suite, manifest_dir: &str) -> Result<(), ReplayError> {
    // Each replay selects one clock against the same ordered grammar oracle.
    // The reader includes the generated collection, so their durations must not be summed.
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "rust",
        "ryo_rust::domain::syntax::service::kind_names",
    );
    ryo_replay::vocabulary_case!(@ordered suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider, "rust", "ryo_rust::domain::rust_syntax::service::RustSyntaxService.kind_names",
        kinds, WalkKinds, "rust_syntax.kind_names", "ordered-kinds"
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
impl ryo_replay::rows::PathQuery for ManifestRole {
    type Provider = Provider;
    const OPERATION: ryo_replay::OperationId =
        ryo_replay::OperationId::new("manifests.primary_role");
    const POINT: &'static str =
        "ryo_rust::domain::manifests::service::ManifestsService.primary_role";
    const REFERENCE: &'static str = "primary.txt";
    fn classify(
        port: &crate::support::contract::FixtureLanguage<ComponentKit>,
        path: &str,
    ) -> &'static str {
        ProjectRole::classify(port, path)
    }
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for Cell {
    fn change(&mut self) -> Result<(), ReplayError> {
        if let Self::Node(id) = self {
            *id ^= 1;
        } else {
            *self = Self::Node(0);
        }
        Ok(())
    }
}
