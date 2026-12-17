//! Crate-level smoke tests for `ryo_go::factory::new` and `GoPoint`.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{Expected, OracleRows, QuietKit, Shape};
use crate::fixtures::reading;
use crate::lib_test::observe::Cell;
use crate::types::GoPoint;
use ryo_language::CatalogMembership;
use ryo_language::CatalogServicePort as _;
use ryo_language::Defines;
use ryo_language::Function;
use ryo_language::PointName;
use ryo_language::RelationsItem;
use ryo_language::Resolves;
use ryo_language::Scope;
use ryo_language::StringLiteral;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use std::collections::BTreeSet;
use std::path::Path;
/// A typed alternate registrar that retains the caller's storage and token policy.
struct CaptureRegistrar<T, S> {
    /// File storage.
    trees: T,
    /// Policy for token spellings.
    tokens: S,
}
impl<
    T: FileTrees,
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
> RegistrarServicePort for CaptureRegistrar<T, S>
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = S;
    fn symbol_table(&self) -> S {
        self.tokens.clone()
    }
}

/// Scenarios exercising the crate's public boundary.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked()` and confirms its fixed vocabulary succeeds.
    Linked,
    /// Registers the concrete walk and project with the selected dictionary factory.
    Registered,
    /// Maps every `GoPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set.
    Fixtures,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("go"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("go"),
    },
    Case {
        name: CaseName("go_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("go.walk.syntax,go.walk.finished,go.walk.tree"),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_23_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value("23"),
    },
];

/// Compare every decoded cell against the hand-written rows for this fixture.
fn check_lookup<R>(expected: &[Expected], path: &str, source: &str)
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let sample = reading::new(QuietKit, QuietKit).reading::<R>(path, source);
    let rows = reading::reading::<R>(&sample, path, source);
    let file = Cell::File(path.to_owned());
    let reference = expected
        .iter()
        .find(|fixture| fixture.rows.iter().any(|row| row.contains(&file)))
        .expect("missing lookup fixture");
    let relation =
        <&str>::from(ryo_provider_fixtures::catalog(QuietKit).name(R::RELATION)).replace('-', "_");
    assert_eq!(reference.relation, relation, "{path}");
    assert_eq!(rows, reference.rows, "{path}");
}

/// Runs one crate-boundary scenario without leaking heap allocations.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = crate::fixtures::contracts::linked()?;
            Ok(if connection.as_ref().identity.name.as_ref() == "go" {
                "go"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(GoPoint::Syntax)) == "go.walk.syntax"
                && <&str>::from(PointName::from(GoPoint::Finished)) == "go.walk.finished"
                && <&str>::from(PointName::from(GoPoint::Tree)) == "go.walk.tree";
            Ok(if exact {
                "go.walk.syntax,go.walk.finished,go.walk.tree"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            check_lookup::<Defines>(
                &fixtures.relations,
                "fields/input.go",
                include_str!("../tests/fixtures/relations/fields/input.go"),
            );
            check_lookup::<Scope>(
                &fixtures.relations,
                "scope_lookup/input.go",
                include_str!("../tests/fixtures/relations/scope_lookup/input.go"),
            );
            check_lookup::<Function>(
                &fixtures.relations,
                "signature_lookup/input.go",
                include_str!("../tests/fixtures/relations/signature_lookup/input.go"),
            );
            check_lookup::<Resolves>(
                &fixtures.relations,
                "spec_lookup/input.go",
                include_str!("../tests/fixtures/relations/spec_lookup/input.go"),
            );
            check_lookup::<StringLiteral>(
                &fixtures.relations,
                "string_token/input.go",
                include_str!("../tests/fixtures/relations/string_token/input.go"),
            );
            let sample = std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/relations/function/input.go"),
            )
            .expect("function fixture must be readable");
            let shape_children = match fixtures.shape {
                Some(Shape::Standard(walk)) => walk(&sample).children.len(),
                None => 0,
            };
            let oracle_reports = fixtures
                .oracle
                .map_or(0, |oracle| oracle(&sample, &OracleRows(Vec::new())).len());
            let valid = shape_children > 0
                && oracle_reports > 0
                && !fixtures.kinds.is_empty()
                && !fixtures.manifests.is_empty()
                && !fixtures.unfilled.is_empty()
                && fixtures.relations.len() == 28
                && fixtures
                    .relations
                    .iter()
                    .map(|fixture| fixture.relation)
                    .collect::<BTreeSet<_>>()
                    .len()
                    == 23;
            Ok(if valid { "23" } else { "other" })
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

/// Register through a typed custom policy.
fn registered() -> Result<&'static str, FixedNamesError> {
    let registrar = CaptureRegistrar {
        tokens: ryo_language::author::concepts::token_words::factory::new(
            wiring::table(QuietKit),
            QuietKit,
        ),
        trees: ryo_provider_fixtures::trees(QuietKit),
    };
    let dependencies = || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(QuietKit),
        context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&registrar.trees).clone();
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: wiring::source(observer),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer,
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: ryo_provider_fixtures::terms(observer),
        }
    });
    let name = crate::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(QuietKit),
        ryo_provider_fixtures::catalog(QuietKit),
        ryo_provider_fixtures::description(QuietKit),
        &registrar,
    )?;
    Ok(if name.as_ref().identity.name.as_ref() == "go" {
        "go"
    } else {
        "other"
    })
}

#[cfg(test)]
#[path = "../tests/support/provider/builder.rs"]
pub(crate) mod wiring;

#[cfg(test)]
#[path = "../tests/support/provider/fixtures.rs"]
pub(crate) mod observe;
