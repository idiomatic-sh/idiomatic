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
        "html",
        "ryo_html::domain::syntax::service::kind_names",
    );
    ryo_replay::vocabulary_case!(fields;
        suite,
        Path::new(manifest_dir).join("tests/fixtures/field_names/case.toml"),
        Provider,
        "html",
        "ryo_html::inbound::use_cases::walk::service::vocabulary",
    );
    ryo_replay::recognition_cases!(
        suite,
        Path::new(manifest_dir).join("tests/fixtures/recognition/case.toml"),
        Provider,
        "ryo_html::domain::language::service::LanguageService.recognizes",
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_html::inbound::use_cases::walk::service::comment" => ("walk.comment", "comment", "input.html"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Reference at "ryo_html::domain::bases::service::BaseReader.based" => ("bases.document", "reference", "input.html"),
        SourceLocation at "ryo_html::outbound::syntax::adapters::swc_html_parser::writer::service::LexicalWriter.lexical" => ("html.lexical", "source_location", "input.html"),
        Comment at "ryo_html::outbound::syntax::adapters::swc_html_parser::adapter::SyntaxSwcHtmlParserAdapter.read" => ("syntax.read", "comment", "input.html"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "html.walk.syntax" => ("walk.syntax", "comment", "input.html"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "html.walk.finished" => ("walk.finished", "comment", "input.html"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment => ("fill.comment", "comment", "input.html"),
        Defines => ("fill.defines", "defines", "input.html"),
        Prose => ("fill.prose", "prose", "input.html"),
        Reference => ("fill.reference", "reference", "input.html"),
        Scope => ("fill.scope", "scope", "input.html"),
        SourceLocation => ("fill.source_location", "source_location", "input.html"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.html"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.html"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Defines at "ryo_html::domain::walked_values::service::WalkedValuesService.defines_rows" => ("rows.defines", "defines", "input.html"),
        Prose at "ryo_html::domain::walked_values::service::WalkedValuesService.prose_rows" => ("rows.prose", "prose", "input.html"),
        Scope at "ryo_html::domain::walked_values::service::WalkedValuesService.scope_rows" => ("rows.scope", "scope", "input.html"),
        Reference at "ryo_html::domain::walked_values::service::WalkedValuesService.reference_rows" => ("rows.reference", "reference", "input.html"),
    );
    suite.finish()
}

/// The project reader decides whether an explicit path is source or configuration.
struct ProjectRole;
impl ryo_replay::rows::PathQuery for ProjectRole {
    type Provider = Provider;
    const OPERATION: ryo_replay::OperationId = ryo_replay::OperationId::new("project.primary_role");
    const POINT: &'static str =
        "ryo_html::inbound::use_cases::project::use_case::ProjectContract.primary_role";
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
