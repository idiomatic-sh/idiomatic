//! Crate-level smoke tests for `ryo_toml::factory::new`, `TomlPoint`,
//! relation collection fixtures, and `ProjectUseCase` behavior.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::fixtures::reading as fixtures_reading;
use crate::types::TomlPoint;
use ryo_language::Comment;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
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
    /// Maps every `TomlPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set and exercises reading and collection checks.
    Fixtures,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("toml"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("toml"),
    },
    Case {
        name: CaseName("toml_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("toml.walk.syntax,toml.walk.finished"),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_11_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value("11"),
    },
];

/// Runs one crate-boundary scenario.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = crate::fixtures::contracts::linked()?;
            Ok(if connection.as_ref().identity.name.as_ref() == "toml" {
                "toml"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(TomlPoint::WalkSyntax)) == "toml.walk.syntax"
                && <&str>::from(PointName::from(TomlPoint::WalkFinished)) == "toml.walk.finished";
            Ok(if exact {
                "toml.walk.syntax,toml.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            contract::check::<Comment>(&fixtures_reading::reading::<Comment>("# hello\n"));
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk)) => !walk("a = 1\n").children.is_empty(),
                None => false,
            };
            let oracle_ok = fixtures
                .oracle
                .is_some_and(|oracle| !oracle("a = 1\n", &OracleRows(Vec::new())).is_empty());
            assert!(shape_ok, "library walk shape fixture must parse a = 1");
            assert!(
                oracle_ok,
                "oracle fixture must detect missing rows on a = 1"
            );
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            Ok(if fixtures.relations.len() == 11 {
                "11"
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
            relations: (),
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
    Ok(if name.as_ref().identity.name.as_ref() == "toml" {
        "toml"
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
