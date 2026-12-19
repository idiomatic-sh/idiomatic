//! Independent component selections for the provider's existing typed conformance fixtures.
use super::contract::Cell;
use super::{conformance, relations};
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
    fn expected(selection: Relation, _file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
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
        conformance::read_catalog_fixture(port, selection, shown, bytes, &mut BTreeSet::new())
            .map(|reading| reading.rows)
            .map_err(ReplayError::new)
    }
}

/// Register each independently selectable fixture with the verified replay suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let root = Path::new(manifest_dir).join("tests/fixtures/relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run_with::<CapturedPath<ProjectRole, _>, _>(
        Path::new(manifest_dir).join("tests/fixtures/paths/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "css",
        "ryo_css::domain::syntax::service::kind_names",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_css::domain::language::service::LanguageService.recognizes",
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_css::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_css::outbound::syntax::adapters::cssparser::writer::service::SheetWriter.sheet_into" => ("css.sheet", "comment", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_css::outbound::syntax::adapters::cssparser::adapter::SyntaxCssparserAdapter.read" => ("syntax.read", "comment", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "css.walk.syntax" => ("walk.syntax", "comment", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "css.walk.finished" => ("walk.finished", "comment", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_css::domain::file_view::service::FileViewService.open" => ("view.open", "comment", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment => ("fill.comment", "comment", "input.css"),
        Reference => ("fill.reference", "reference", "input.css"),
        SourceLocation => ("fill.source_location", "source_location", "input.css"),
        StaticImport => ("fill.static_import", "static_import", "input.css"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.css"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Reference at "ryo_css::domain::walked_targets::service::TargetWriter.reference_rows" => ("rows.reference", "reference", "input.css"),
        StaticImport at "ryo_css::domain::walked_targets::service::TargetWriter.static_import_rows" => ("rows.static_import", "static_import", "input.css"),
        StringLiteral at "ryo_css::domain::walked_targets::service::TargetWriter.string_literal_rows" => ("rows.string_literal", "string_literal", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        StringLiteral at "ryo_css::domain::nodes::service::emit_owned_string_rows" => ("nodes.owned_string_rows", "string_literal", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Reference at "ryo_css::domain::tokens::service::emit_url_rows" => ("tokens.url_rows", "reference", "input.css"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_css::domain::buffers::service::BuffersService.reset_after_file" => ("worker.reset", "comment", "input.css"),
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
        "ryo_css::inbound::use_cases::project::use_case::ProjectContract.primary_role";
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
