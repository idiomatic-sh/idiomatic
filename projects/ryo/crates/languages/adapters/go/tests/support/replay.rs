//! Independent component selections for the provider's existing typed conformance fixtures.

use super::conformance::FixtureReader;
use super::observe::Cell;
use super::relations;
use crate::support::contract::FixtureLanguage;
use ryo_language::Relation;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_replay::rows::{CapturedPath, PathQuery, RowOracle, RowProvider};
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
        if let Some(shown) = file
            && let Some(expected) = relations::lookup_expected(selection, shown)
        {
            return Ok(expected.reading.rows);
        }
        relations::catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == selection)
            .map(|fixture| fixture.expected.reading.rows)
            .ok_or_else(|| ReplayError::new("missing relation oracle"))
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
        FixtureReader::new(port.as_ref().walk.open())
            .read(port, selection, shown, bytes, &mut BTreeSet::new())
            .map_err(ReplayError::new)
    }
}

/// Register each independently selectable fixture with the verified replay suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let root = Path::new(manifest_dir).join("tests/fixtures/relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    register_manifests(&mut suite)?;
    suite.run_with::<CapturedPath<ProjectRole, _>, _>(
        Path::new(manifest_dir).join("tests/fixtures/paths/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    register_grammar(&mut suite, manifest_dir)?;
    ryo_replay::note_read_case!(
        @select suite,
        root,
        Provider,
        "manifest.analyzed_source",
        "ryo_go::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem.read",
        "static_import/input.go",
        "note.bin",
        ryo_provider_fixtures::collect,
        |out| out.partials().is_empty()
            && out.rows().len() == 1
            && out.rows().get(&Relation::AnalyzedSource) == Some(&vec![vec![0_u64]]),
    );
    ryo_replay::note_read_case!(
        suite,
        root,
        Provider,
        "ryo_go::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in",
        "static_import/input.go",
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
        "input.go",
        "ryo_go::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.write"
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.go",
        "notes.extract",
        "ryo_go::domain::fact_notes::service::FactNotesService.noted"
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "go.worker.reset" => ("worker.reset", "comment", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "go.parser.reset" => ("parser.reset", "comment", "input.go"),
    );
    register_file_rows(&mut suite, &root)?;
    register_lookups(&mut suite, &root)?;
    register_syntax_passes(&mut suite, &root)?;
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Requirements as Entry at "ryo_go::domain::module_lines::service::ModuleLinesService.requirements" => ("module_lines.requirements", "entry", "input.go.mod", "entry/go.mod"),
        Entry at "ryo_go::domain::modfile::service::ModfileService.read" => ("modfile.read", "entry", "input.go.mod", "entry/go.mod"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_go::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_go::outbound::syntax::adapters::tree_sitter_go::adapter::SyntaxTreeSitterGoAdapter.read" => ("syntax.read", "comment", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "go.walk.syntax" => ("walk.syntax", "comment", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "go.walk.finished" => ("walk.finished", "comment", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Annotates => ("fill.annotates", "annotates", "input.go"),
        Assigns => ("fill.assigns", "assigns", "input.go"),
        CallArgument => ("fill.call_argument", "call_argument", "input.go"),
        Comment => ("fill.comment", "comment", "input.go"),
        Defines => ("fill.defines", "defines", "input.go"),
        Directive => ("fill.directive", "directive", "input.go"),
        Entry => ("fill.entry", "entry", "input.go.mod", "entry/go.mod"),
        Function => ("fill.function", "function", "input.go"),
        Inherits => ("fill.inherits", "inherits", "input.go"),
        Mapping => ("fill.mapping", "mapping", "input.go.mod", "mapping/go.mod"),
        Parameter => ("fill.parameter", "parameter", "input.go"),
        Reference => ("fill.reference", "reference", "input.go"),
        Resolves => ("fill.resolves", "resolves", "input.go"),
        Scope => ("fill.scope", "scope", "input.go"),
        SourceLocation => ("fill.source_location", "source_location", "input.go"),
        StaticCall => ("fill.static_call", "static_call", "input.go"),
        StaticImport => ("fill.static_import", "static_import", "input.go"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.go"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.go"),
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
        "ryo_go::inbound::use_cases::project::use_case::ProjectContract.primary_role";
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
        suite, Provider, super::conformance::LoadedManifestCase,
        super::conformance::load_replay_manifest, super::conformance::replay_manifest;
        FilePackage, "file_package", "workspace",
            "ryo_go::domain::manifests::collections::manifests::file_package::item::FilePackageItem.read";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-module",
            "ryo_go::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem.read";
        PackageDependency, "package_dependency", "workspace",
            "ryo_go::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem.read";
        SourceDependency, "source_dependency", "workspace",
            "ryo_go::domain::manifests::service::ManifestsService.links_demand" as "manifests.links_demand";
        SourceDependency, "source_dependency", "workspace",
            "ryo_go::domain::links::service::LinkResolver.linked" as "links.resolve";
        FilePackage, "file_package", "workspace",
            "ryo_go::domain::modules::service::ModuleAssembler.assemble" as "modules.assemble";
        SourceDependency, "source_dependency", "workspace",
            "ryo_go::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem.read";
        WorkspaceMember, "workspace_member", "workspace",
            "ryo_go::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem.read";
        PackageDependency, "gomod-valid", "gomod-valid",
            "ryo_go::outbound::manifest_reading::adapters::gomod::adapter::ManifestReadingGomodAdapter.declared" as "parser.gomod.valid";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-module",
            "ryo_go::outbound::manifest_reading::adapters::gomod::adapter::ManifestReadingGomodAdapter.declared" as "parser.gomod.invalid";
    );
    Ok(())
}

/// Replay each file-wide projection with its complete typed row oracle.
fn register_file_rows(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        DefinesRows as Defines at "ryo_go::domain::definitions::service::DefinitionsService.defines_rows" => ("rows.defines", "defines", "input.go"),
        AssignmentStatements as Assigns at "ryo_go::domain::assignments::service::StatementWriter.statement_rows" => ("assignments.statements", "assigns", "input.go"),
        AssignsRows as Assigns at "ryo_go::domain::definitions::service::DefinitionsService.assigns_rows" => ("rows.assigns", "assigns", "input.go"),
        AnnotatesRows as Annotates at "ryo_go::domain::definitions::service::DefinitionsService.annotates_rows" => ("rows.annotates", "annotates", "input.go"),
        FunctionRows as Function at "ryo_go::domain::signatures::service::SignatureWriter.function_rows" => ("rows.function", "function", "input.go"),
        ParameterRows as Parameter at "ryo_go::domain::signatures::service::SignatureWriter.parameter_rows" => ("rows.parameter", "parameter", "input.go"),
        StaticImportRows as StaticImport at "ryo_go::domain::go_names::service::NameWriter.static_import_rows" => ("rows.static_import", "static_import", "input.go"),
        StaticCallRows as StaticCall at "ryo_go::domain::go_names::service::NameWriter.static_call_rows" => ("rows.static_call", "static_call", "input.go"),
        CallArgumentRows as CallArgument at "ryo_go::domain::go_names::service::NameWriter.call_argument_rows" => ("rows.call_argument", "call_argument", "input.go"),
        DecodedStrings as StringLiteral at "ryo_go::domain::literals::service::StringDecoder.decode_strings" => ("literals.decode", "string_literal", "input.go"),
        StringLiteralRows as StringLiteral at "ryo_go::domain::go_names::service::NameWriter.string_literal_rows" => ("rows.string_literal", "string_literal", "input.go"),
        DirectiveRows as Directive at "ryo_go::domain::constraints::service::DirectiveWriter.directive_rows" => ("rows.directive", "directive", "input.go"),
        SourceLocationRows as SourceLocation at "ryo_go::domain::file_view::service::LocationWriter.source_location_rows" => ("rows.source_location", "source_location", "input.go"),
        ScopeRows as Scope at "ryo_go::domain::scopes::service::ScopeWriter.scope_rows" => ("rows.scope", "scope", "input.go"),
        ReferenceRows as Reference at "ryo_go::domain::slots::service::SlotsService.reference_rows" => ("rows.reference", "reference", "input.go"),
        ResolvesRows as Resolves at "ryo_go::domain::specs::service::ResolutionWriter.resolves_rows" => ("rows.resolves", "resolves", "input.go"),
    );
    Ok(())
}

/// Select one leaf through its production relation and compare complete decoded rows.
fn register_lookups(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::row_cases!(suite,root,Provider,Relation;
        FieldsService as Defines at "ryo_go::domain::fields::service::FieldsService.field_type" => ("fields.field_type", "fields", "input.go"),
        ScopeLookupService as Scope at "ryo_go::domain::scope_lookup::service::ScopeLookupService.scope_owner" => ("scope_lookup.scope_owner", "scope_lookup", "input.go"),
        SignatureLookupService as Function at "ryo_go::domain::signature_lookup::service::SignatureLookupService.signature" => ("signature_lookup.signature", "signature_lookup", "input.go"),
        SpecLookupService as Resolves at "ryo_go::domain::spec_lookup::service::SpecLookupService.holder" => ("spec_lookup.holder", "spec_lookup", "input.go"),
        StringTokenService as StringLiteral at "ryo_go::domain::string_token::service::StringTokenService.string_token" => ("string_token.string_token", "string_token", "input.go"),
    );
    Ok(())
}

/// Select path recognition and ordered kind names through the linked walk.
fn register_grammar(suite: &mut Suite, manifest_dir: &str) -> Result<(), ReplayError> {
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "go",
        "ryo_go::domain::syntax::service::kind_names",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_go::domain::language::service::LanguageService.recognizes",
    );
    Ok(())
}

/// Time syntax passes against independently specified nodes, child edges and definition rows.
fn register_syntax_passes(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxChild at "ryo_go::domain::grammar::service::GrammarAssembler.assemble" => ("syntax.grammar", "syntax_child", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxChild at "ryo_go::domain::tree_shapes::service::TreeShapesService.find_into" => ("syntax.shapes", "syntax_child", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxChild at "ryo_go::domain::pieces::service::PieceArranger.arrange" => ("syntax.arrange", "syntax_child", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxChild at "ryo_go::domain::roles::service::RoleClassifier.classify" => ("fields.classify", "syntax_child", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxTree at "ryo_go::domain::declarations::service::DeclarationsService.function" => ("syntax.function", "syntax_tree", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Defines at "ryo_go::domain::expressions::service::ExpressionsService.interface" => ("syntax.interface", "defines", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Defines at "ryo_go::domain::statements::service::StatementsService.type_switch" => ("syntax.type_switch", "defines", "input.go"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxChild at "ryo_go::domain::siblings::service::DeclarationReader.name_or_type" => ("fields.declaration", "syntax_child", "input.go"),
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
