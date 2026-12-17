//! Crate-level smoke tests for `ryo_markdown::factory::new`, `MarkdownPoint`,
//! and `ProjectUseCase` absence behavior.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::types::MarkdownPoint;
use ryo_language::AbsenceCause;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, Repository, RootPath,
};
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::types::Coverage;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::{Comment, Relation};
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

/// Scenarios exercising the crate's public boundary and project absence behavior.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked()` and confirms its fixed vocabulary succeeds.
    Linked,
    /// Registers the concrete walk and project with the selected dictionary factory.
    Registered,
    /// Maps every `MarkdownPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set.
    Fixtures,
    /// Exercises `ProjectUseCase` directly for empty requests, preserved entries, and exact absence reasons.
    ProjectBehavior,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("markdown"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("markdown"),
    },
    Case {
        name: CaseName("markdown_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("markdown.walk.syntax,markdown.walk.finished"),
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
        expect: Expect::Value("ok"),
    },
];

/// Verifies `ProjectUseCase` empty-request resolution, preserved observed entries, and exact manifest absence reasons.
fn check_project_behavior() {
    let contract = crate::inbound::use_cases::project::factory::new(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    );
    assert!(
        contract.manifests().is_empty(),
        "markdown declares no manifests"
    );
    let observed = ObservedEntries::from(vec![
        EntryObservation {
            path: FilePath::from("README.md".to_owned()),
            state: ObservedEntryState::File,
        },
        EntryObservation {
            path: FilePath::from("docs/guide.md".to_owned()),
            state: ObservedEntryState::Missing,
        },
    ]);
    let root = RootPath::from(String::new());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let request = ProjectRequest {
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
    let resolved = contract
        .resolve(&request)
        .unwrap_or_else(|err| panic!("empty project resolution failed: {err}"));
    assert!(resolved.refused.is_empty(), "empty request refuses nothing");
    assert!(
        resolved.consulted.is_empty(),
        "markdown consults no manifests"
    );
    assert!(
        resolved.unlisted.is_empty(),
        "markdown produces no unlisted paths"
    );
    assert_eq!(
        resolved.observed_entries,
        observed.as_ref(),
        "observed entries must be preserved in order"
    );
    let connection = crate::fixtures::contracts::linked()
        .unwrap_or_else(|err| panic!("linking markdown failed: {err}"));
    assert_eq!(
        connection
            .as_ref()
            .project
            .coverage(Relation::ModuleIdentity),
        Coverage::Absent(AbsenceCause::NotYetRead),
        "module_identity must report NotYetRead"
    );
    for relation in [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::SourceDependency,
        Relation::ManifestDiagnostic,
        Relation::ProjectNamespaceMembership,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ] {
        assert_eq!(
            connection.as_ref().project.coverage(relation),
            Coverage::Absent(AbsenceCause::NoManifests),
            "{relation:?} must report NoManifests"
        );
    }
}

/// Runs one crate-boundary scenario.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = crate::fixtures::contracts::linked()?;
            Ok(
                if connection.as_ref().identity.name.as_ref() == "markdown" {
                    "markdown"
                } else {
                    "other"
                },
            )
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(MarkdownPoint::WalkSyntax))
                == "markdown.walk.syntax"
                && <&str>::from(PointName::from(MarkdownPoint::WalkFinished))
                    == "markdown.walk.finished";
            Ok(if exact {
                "markdown.walk.syntax,markdown.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk)) => !walk("# Title\n\nBody.\n").children.is_empty(),
                None => false,
            };
            let oracle_ok = fixtures
                .oracle
                .is_some_and(|oracle| oracle("# Title\n", &OracleRows(Vec::new())).is_empty());
            assert!(shape_ok, "library walk shape fixture must parse # Title");
            assert!(oracle_ok, "oracle fixture must agree on empty rows");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            let _proj = crate::fixtures::contracts::project();
            let answer = crate::fixtures::reading::reading::<Comment>("<!-- a -->\n");
            crate::domain::relations::collections::relations::fixtures::contract::check::<Comment>(
                &answer,
            );
            Ok(if fixtures.relations.len() == 12 {
                "12"
            } else {
                "other"
            })
        }
        Scenario::ProjectBehavior => {
            check_project_behavior();
            Ok("ok")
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
            relations: ryo_language::author::concepts::targets::factory::new(observer),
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
    Ok(if name.as_ref().identity.name.as_ref() == "markdown" {
        "markdown"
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
