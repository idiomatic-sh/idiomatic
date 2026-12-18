//! Crate-level smoke tests for `ryo_css::factory::new`, `CssPoint`, and fixtures.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::types::CssPoint;
use ryo_language::AbsenceCause;
use ryo_language::CatalogServicePort as _;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::Coverage;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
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
    /// Maps every `CssPoint` variant into its exact `PointName`.
    Points,
    /// Checks `project` coverage returns `AbsenceCause::NoManifests` for every manifest relation.
    ProjectBehavior,
    /// Builds the crate's typed fixtures set.
    Fixtures,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("css"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("css"),
    },
    Case {
        name: CaseName("css_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("css.walk.syntax,css.walk.finished"),
    },
    Case {
        name: CaseName("project_behavior"),
        word: Word::Succeeds,
        input: || Scenario::ProjectBehavior,
        expect: Expect::Value("8"),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_10_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value("10"),
    },
];

/// Runs one crate-boundary scenario.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = crate::fixtures::contracts::linked()?;
            Ok(if connection.as_ref().identity.name.as_ref() == "css" {
                "css"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(CssPoint::WalkSyntax)) == "css.walk.syntax"
                && <&str>::from(PointName::from(CssPoint::WalkFinished)) == "css.walk.finished";
            Ok(if exact {
                "css.walk.syntax,css.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::ProjectBehavior => {
            let connection = crate::fixtures::contracts::linked()?;
            let project = connection.as_ref().project.as_ref();
            let absent_count = ryo_provider_fixtures::catalog(QuietKit)
                .all()
                .iter()
                .filter(|&&rel| {
                    project.coverage(rel) == Coverage::Absent(AbsenceCause::NoManifests)
                })
                .count();
            Ok(if absent_count == 8 { "8" } else { "other" })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk_fn)) => !walk_fn("a { color: red; }").children.is_empty(),
                None => false,
            };
            let oracle_ok = fixtures.oracle.is_some_and(|oracle_fn| {
                !oracle_fn("/* c */ a {}", &OracleRows(Vec::new())).is_empty()
            });
            assert!(shape_ok, "library walk shape fixture must parse a rule");
            assert!(oracle_ok, "oracle fixture must detect missing comment rows");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            Ok(if fixtures.relations.len() == 10 {
                "10"
            } else {
                "other"
            })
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
            relations: wiring::target_roles(observer),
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
    Ok(if name.as_ref().identity.name.as_ref() == "css" {
        "css"
    } else {
        "other"
    })
}

#[cfg(test)]
#[path = "../tests/support/provider/factory.rs"]
pub(crate) mod wiring;

#[cfg(test)]
#[path = "../tests/support/provider/fixtures.rs"]
pub(crate) mod observe;
