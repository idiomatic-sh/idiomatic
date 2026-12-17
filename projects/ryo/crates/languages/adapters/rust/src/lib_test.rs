//! Crate-level smoke tests for `ryo_rust::factory::new` and `RustPoint`.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::types::RustPoint;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use std::cell::Cell;
/// A typed alternate registrar that retains the caller's storage and token policy.
struct CaptureRegistrar<T, S> {
    /// Storage requests observed during registration.
    storage_requested: Cell<bool>,
    /// Token policy requests observed during registration.
    tokens_requested: Cell<bool>,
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
        assert!(!self.storage_requested.replace(true));
        &self.trees
    }
    type Table = S;
    fn symbol_table(&self) -> S {
        assert!(!self.tokens_requested.replace(true));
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
    /// Maps every `RustPoint` variant into its exact `PointName`.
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
        expect: Expect::Value("rust"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("rust"),
    },
    Case {
        name: CaseName("rust_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value(
            "rust.walk.syntax,rust.walk.finished,rust.walk.tree,rust.project.spread",
        ),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_25_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value(if cfg!(bless) { "empty" } else { "25" }),
    },
];

/// Runs one crate-boundary scenario without leaking heap allocations.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = crate::fixtures::contracts::linked()?;
            Ok(if connection.as_ref().identity.name.as_ref() == "rust" {
                "rust"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(RustPoint::WalkSyntax)) == "rust.walk.syntax"
                && <&str>::from(PointName::from(RustPoint::WalkFinished)) == "rust.walk.finished"
                && <&str>::from(PointName::from(RustPoint::WalkTree)) == "rust.walk.tree"
                && <&str>::from(PointName::from(RustPoint::ProjectSpread)) == "rust.project.spread";
            Ok(if exact {
                "rust.walk.syntax,rust.walk.finished,rust.walk.tree,rust.project.spread"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk)) => !walk("fn f() {}").children.is_empty(),
                None => false,
            };
            let oracle_ok = fixtures
                .oracle
                .is_some_and(|oracle| !oracle("fn f() {}", &OracleRows(Vec::new())).is_empty());
            assert!(shape_ok, "library walk shape fixture must parse fn f()");
            assert!(oracle_ok, "oracle fixture must find fn f()");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.manifests.is_empty(),
                "manifest fixtures must be present"
            );
            if cfg!(bless) {
                assert_ne!(crate::fixtures::relations::unfilled().len(), 0_usize);
                assert_eq!(fixtures.unfilled.len(), 0_usize);
                assert_eq!(fixtures.relations.len(), 0_usize);
                return Ok("empty");
            }
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            Ok(if fixtures.relations.len() == 25 {
                "25"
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
        storage_requested: Cell::new(false),
        tokens_requested: Cell::new(false),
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
            source: (),
            diagnostics: (),
            relations: wiring::roles(
                observer,
                ryo_language::author::concepts::keys::factory::new(observer),
            ),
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
    assert!(registrar.storage_requested.get() && registrar.tokens_requested.get());
    Ok(if name.as_ref().identity.name.as_ref() == "rust" {
        "rust"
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
