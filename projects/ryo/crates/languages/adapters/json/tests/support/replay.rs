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
    fn expected(selection: Relation, _file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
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

/// Register each independently selectable fixture with the verified replay suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let root = Path::new(manifest_dir).join("tests/fixtures/relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<ryo_replay::rows::CapturedPath<ProjectRole>>(
        Path::new(manifest_dir).join("tests/fixtures/paths/case.toml"),
    )?;
    ryo_replay::vocabulary_case!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/vocabulary/case.toml"),
        Provider,
        "json",
        "ryo_json::domain::syntax::service::kind_names",
    );
    ryo_replay::vocabulary_case!(fields;
        suite,
        Path::new(manifest_dir).join("tests/fixtures/field_names/case.toml"),
        Provider,
        "json",
        "ryo_json::inbound::use_cases::walk::service::vocabulary",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_json::domain::language::service::LanguageService.recognizes",
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_json::inbound::use_cases::walk::service::comment" => ("walk.comment", "comment", "input.jsonc"),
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
impl ryo_replay::rows::PathQuery for ProjectRole {
    type Provider = Provider;
    const OPERATION: ryo_replay::OperationId = ryo_replay::OperationId::new("project.primary_role");
    const POINT: &'static str =
        "ryo_json::inbound::use_cases::project::use_case::ProjectContract.primary_role";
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
