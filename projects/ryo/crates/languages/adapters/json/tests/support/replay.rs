//! Independent component selections for the provider's existing typed conformance fixtures.
use super::contract::Cell;
use super::{conformance, relations};
use crate::support::contract::FixtureLanguage;
use ryo_language::{PrimaryFileRole, Relation, SourcePath};
use ryo_replay::rows::{CapturedPath, PathQuery, RowProvider};
use ryo_replay::{ComponentKit, Counterexample, OperationId, ReplayError, Suite};
use std::collections::BTreeSet;
use std::path::Path;

/// Compose the real provider and use its conformance row decoder for one requested relation.
pub(crate) struct Provider;
impl RowProvider for Provider {
    type Selection = Relation;
    type Port = FixtureLanguage;
    type Cell = Cell;
    fn open(kit: ComponentKit) -> Result<Self::Port, ReplayError> {
        FixtureLanguage::linked(kit).map_err(|error| ReplayError::new(error.to_string()))
    }
    fn expected(selection: Relation, _file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        relations::catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == selection)
            .map(|fixture| fixture.expected.reading.rows)
            .ok_or_else(|| ReplayError::new("missing relation oracle"))
    }
    fn read(
        port: &FixtureLanguage,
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
    suite.run::<CapturedPath<ProjectRole>>(
        Path::new(manifest_dir).join("tests/fixtures/paths/case.toml"),
    )?;
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "json",
        "ryo_json::domain::syntax::service::kind_names",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_json::domain::language::service::LanguageService.recognizes",
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_json::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.jsonc"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SourceLocation at "ryo_json::domain::model::service::ModelService.clear" => ("model.clear_lines", "source_location", "input.json"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Mapping at "ryo_json::domain::model::service::ModelService.clear" => ("model.clear", "mapping", "input.json"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Mapping at "ryo_json::domain::walked_values::service::FileViews.places" => ("values.places", "mapping", "input.json"),
        Comment at "ryo_json::outbound::syntax::adapters::jsonc_parser::adapter::SyntaxJsoncParserAdapter.read" => ("syntax.read", "comment", "input.jsonc"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "json.walk.syntax" => ("walk.syntax", "comment", "input.jsonc"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "json.walk.finished" => ("walk.finished", "comment", "input.jsonc"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_json::domain::file_view::service::FileViewService.open" => ("view.open", "comment", "input.jsonc"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment => ("fill.comment", "comment", "input.jsonc"),
        Entry => ("fill.entry", "entry", "input.json"),
        Mapping => ("fill.mapping", "mapping", "input.json"),
        SequenceElement => ("fill.sequence_element", "sequence_element", "input.json"),
        SourceLocation => ("fill.source_location", "source_location", "input.json"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.json"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.json"),
    );
    suite.finish()
}

/// The project reader decides whether an explicit path is source or configuration.
struct ProjectRole;
impl PathQuery for ProjectRole {
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("project.primary_role");
    const POINT: &'static str =
        "ryo_json::inbound::use_cases::project::use_case::ProjectContract.primary_role";
    const REFERENCE: &'static str = "primary.txt";
    fn classify(port: &FixtureLanguage, path: &str) -> &'static str {
        match port.project().primary_role(SourcePath::from(path)) {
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
