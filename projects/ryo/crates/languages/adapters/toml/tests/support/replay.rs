//! Independent component selections for the provider's existing typed conformance fixtures.
use super::contract::Cell;
use super::{conformance, contract, relations};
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
            .and_then(|reading| {
                if contract::matches_answer(selection, reading.answer.as_ref()) {
                    Ok(reading.rows)
                } else {
                    Err(format!(
                        "unexpected fill answer for {selection:?}: {:?}",
                        reading.answer
                    ))
                }
            })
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
        "toml",
        "ryo_toml::domain::syntax::service::kind_names",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_toml::domain::language::service::LanguageService.recognizes",
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_toml::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxError at "ryo_toml::outbound::syntax::adapters::toml_parser::adapter::SyntaxTomlParserReader.publish" => ("toml.publish", "syntax_error", "input.toml"),
        Mapping at "ryo_toml::domain::model::service::ModelService.clear" => ("model.clear", "mapping", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Mapping at "ryo_toml::domain::walked_documents::service::FileViews.build" => ("document.build", "mapping", "input.toml"),
        Comment at "ryo_toml::outbound::syntax::adapters::toml_parser::adapter::SyntaxTomlParserReader.parse_events" => ("toml.events", "comment", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_toml::outbound::syntax::adapters::toml_parser::adapter::SyntaxTomlParserAdapter.read" => ("syntax.read", "comment", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "toml.walk.syntax" => ("walk.syntax", "comment", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "toml.walk.finished" => ("walk.finished", "comment", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_toml::domain::file_view::service::FileViewService.open" => ("view.open", "comment", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment => ("fill.comment", "comment", "input.toml"),
        Entry => ("fill.entry", "entry", "input.toml"),
        Mapping => ("fill.mapping", "mapping", "input.toml"),
        SequenceElement => ("fill.sequence_element", "sequence_element", "input.toml"),
        SourceLocation => ("fill.source_location", "source_location", "input.toml"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.toml"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Entry at "ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows" => ("rows.entry", "entry", "input.toml"),
        SequenceElement at "ryo_toml::domain::walked_values::service::WalkedValuesService.sequence_element_rows" => ("rows.sequence_element", "sequence_element", "input.toml"),
        StringLiteral at "ryo_toml::domain::walked_values::service::WalkedValuesService.string_literal_rows" => ("rows.string_literal", "string_literal", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Entry at "ryo_toml::domain::documents::service::DocumentReader.visit_document" => ("document.visit", "entry", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Mapping at "ryo_toml::domain::key_slots::service::SlotReset.clear" => ("key_slots.clear", "mapping", "input.toml"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        StringLiteral at "ryo_toml::domain::buffers::service::BuffersService.reset_after_file" => ("worker.reset", "string_literal", "input.toml"),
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
        "ryo_toml::inbound::use_cases::project::use_case::ProjectContract.primary_role";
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
