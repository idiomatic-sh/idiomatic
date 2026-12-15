//! Crate-level smoke tests for `ryo_markdown::factory::new`, `MarkdownPoint`,
//! and `ProjectUseCase` absence behavior.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::types::MarkdownPoint;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    AbsenceCause, Coverage, EntryObservation, FilePath, FixedNamesError, GivenProjectInventory,
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk, ObservedEntries,
    ObservedEntryState, PointName, ProjectEngine, ProjectRequest, ProjectSearchScope, Relation,
    Repository, RootPath, WalkFactoryServicePort,
};

/// Test registrar verifying that `factory::new` passes concrete walk and project implementations.
struct CaptureRegistrar<T> {
    /// File storage selected for this provider.
    trees: T,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P, T> = (
    &'a mut CaptureRegistrar<T>,
    LanguageName,
    LanguageBuild,
    W,
    P,
);

/// Retain the concrete walk and project together with the test registrar.
struct PendingRegistration<'a, W, P, T>(RegistrationInputs<'a, W, P, T>);

impl<'a, W, P, T> From<RegistrationInputs<'a, W, P, T>> for PendingRegistration<'a, W, P, T> {
    fn from(inputs: RegistrationInputs<'a, W, P, T>) -> Self {
        Self(inputs)
    }
}

impl<I: Instruments, T: ryo_language::FileTrees> LanguageRegistration<I> for CaptureRegistrar<T> {
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = ryo_language::SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        ryo_language::SymbolTableService
    }
    type Registered = LanguageName;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, ryo_language::SymbolTableService, T>, P, T>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D, T: ryo_language::FileTrees> ryo_language::RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, ryo_language::SymbolTableService, T>, P, T>
where
    F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_language::Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageName;

    fn register(self) -> Self::Registered {
        let (_registrar, name, _build, _walk, _project) = self.0;
        name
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
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    );
    assert!(
        contract.manifests().is_empty(),
        "markdown declares no manifests"
    );
    let observed = ObservedEntries::new(vec![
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
        observed.as_slice(),
        "observed entries must be preserved in order"
    );
    let connection = crate::fixtures::contracts::linked()
        .unwrap_or_else(|err| panic!("linking markdown failed: {err}"));
    assert_eq!(
        connection.project().coverage(Relation::ModuleIdentity),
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
            connection.project().coverage(relation),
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
            Ok(if connection.name().as_ref() == "markdown" {
                "markdown"
            } else {
                "other"
            })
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
                Some(crate::fixtures::contract::Shape::Walk(walk)) => {
                    !walk("# Title\n\nBody.\n").children.is_empty()
                }
                None => false,
            };
            let oracle_ok = fixtures.oracle.is_some_and(|oracle| {
                oracle(
                    "# Title\n",
                    &crate::fixtures::contract::OracleRows(Vec::new()),
                )
                .is_empty()
            });
            assert!(shape_ok, "library walk shape fixture must parse # Title");
            assert!(oracle_ok, "oracle fixture must agree on empty rows");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.unfilled.is_empty(),
                "unfilled explanations must be present"
            );
            let _proj = crate::fixtures::contracts::project();
            let answer = crate::fixtures::reading::reading::<ryo_language::Comment>("<!-- a -->\n");
            crate::domain::relations::collections::relations::fixtures::contract::check::<
                ryo_language::Comment,
            >(&answer);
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
    run(CASES, Word::Succeeds, subject);
}

/// Register through a typed custom policy.
fn registered() -> Result<&'static str, FixedNamesError> {
    let mut registrar = CaptureRegistrar {
        trees: ryo_language::testing::trees::factory::new(QuietKit),
    };
    let dependencies = || ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(QuietKit).files(),
        context: ryo_language::factory::new(QuietKit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&registrar.trees).clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::TargetsService,
        },
    })
    .registration();
    let name = crate::factory::new(QuietKit, selected, dictionaries, &mut registrar)?;
    Ok(if name.as_ref() == "markdown" {
        "markdown"
    } else {
        "other"
    })
}
