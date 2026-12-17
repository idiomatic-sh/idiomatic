//! Crate-level smoke tests for `ryo_html::factory::new`, `HtmlPoint`, and
//! `ProjectUseCase` behavior.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{QuietKit, Shape};
use crate::fixtures::contracts;
use crate::types::HtmlPoint;
use ryo_language::AbsenceCause;
use std::cell::Cell;

use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::types::Coverage;

use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;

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

/// Scenarios exercising the crate's public boundary and project behavior.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Links the language via `linked()` and confirms its fixed vocabulary succeeds.
    Linked,
    /// Registers the concrete walk and project with the selected dictionary factory.
    Registered,
    /// Maps every `HtmlPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set.
    Fixtures,
    /// Exercises `ProjectUseCase` directly for empty and observed-entry requests.
    ProjectBehavior,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("html"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("html"),
    },
    Case {
        name: CaseName("html_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("html.walk.syntax,html.walk.finished"),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_12_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value("12"),
    },
    Case {
        name: CaseName("project_behavior"),
        word: Word::Succeeds,
        input: || Scenario::ProjectBehavior,
        expect: Expect::Value("no-manifests"),
    },
];

/// Exercises `ProjectUseCase` on observed entries and confirms all 8 manifest relations report `NoManifests`.
fn probe_project_behavior() -> &'static str {
    let reader = contracts::project();
    assert!(
        reader.manifests().is_empty(),
        "HTML declares zero manifest filenames"
    );
    let observed = ObservedEntries::from(vec![EntryObservation {
        path: FilePath::from("docs/index.html".to_owned()),
        state: ObservedEntryState::File,
    }]);
    let root = RootPath::from(String::new());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let req = ProjectRequest {
        root: &root,
        repository: Repository::Disk,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let done = reader
        .resolve(&req)
        .expect("empty HTML project resolution must succeed");
    assert_eq!(
        done.observed_entries.as_slice(),
        observed.as_ref(),
        "observed entries must be preserved in order"
    );
    assert!(
        done.refused.is_empty() && done.consulted.is_empty() && done.unlisted.is_empty(),
        "HTML project resolution reports no refusals, consulted, or unlisted paths"
    );
    let linked_project = ryo_language::link!(@project reader,QuietKit,wiring::table(QuietKit));
    let manifest_relations = [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::SourceDependency,
        Relation::ManifestDiagnostic,
        Relation::ModuleIdentity,
        Relation::ProjectNamespaceMembership,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ];
    let absent_all = manifest_relations
        .iter()
        .all(|&rel| linked_project.coverage(rel) == Coverage::Absent(AbsenceCause::NoManifests));
    if absent_all {
        "no-manifests"
    } else {
        "unexpected"
    }
}

/// Runs one crate-boundary scenario.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = contracts::linked()?;
            Ok(if connection.as_ref().identity.name.as_ref() == "html" {
                "html"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(HtmlPoint::WalkSyntax)) == "html.walk.syntax"
                && <&str>::from(PointName::from(HtmlPoint::WalkFinished)) == "html.walk.finished";
            Ok(if exact {
                "html.walk.syntax,html.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk_fn)) => !walk_fn("<p>hi</p>").children.is_empty(),
                None => false,
            };
            assert!(shape_ok, "library walk shape fixture must parse <p>hi</p>");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            Ok(if fixtures.relations.len() == 12 {
                "12"
            } else {
                "other"
            })
        }
        Scenario::ProjectBehavior => Ok(probe_project_behavior()),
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
            source: wiring::source(observer),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer,
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: wiring::base_roles(observer),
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
    Ok(if name.as_ref().identity.name.as_ref() == "html" {
        "html"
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
