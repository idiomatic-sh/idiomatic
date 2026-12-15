//! Crate-level smoke tests for `ryo_html::factory::new`, `HtmlPoint`, and
//! `ProjectUseCase` behavior.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{QuietKit, Shape};
use crate::fixtures::contracts;
use crate::types::HtmlPoint;
use ryo_language::author::concepts::targets::service::TargetResolutionService;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    AbsenceCause, BaseRoles, CellsService, Coverage, DiagnosticRowsService, Dictionaries,
    EntryObservation, FilePath, FileTrees, FixedNamesError, GivenProjectInventory, Instruments,
    LanguageBuild, LanguageName, LanguageRegistration, LinkedProject, NumberedWalk,
    ObservedEntries, ObservedEntryState, PointName, ProjectDependencies, ProjectEngine,
    ProjectInputsServicePort as _, ProjectRequest, ProjectSearchScope, RegistrationServicePort,
    Relation, Repository, RootPath, SourceTextService, SymbolTableService, TargetsService,
    TextRoles, WalkFactoryServicePort, WalkSelection,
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

impl<I: Instruments, T: FileTrees> LanguageRegistration<I> for CaptureRegistrar<T> {
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        SymbolTableService
    }
    type Registered = LanguageName;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, SymbolTableService, T>, P, T>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D, T: FileTrees> RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, SymbolTableService, T>, P, T>
where
    F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageName;

    fn register(self) -> Self::Registered {
        let (_registrar, name, _build, _walk, _project) = self.0;
        name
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
    let observed = ObservedEntries::new(vec![EntryObservation {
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
        observed.as_slice(),
        "observed entries must be preserved in order"
    );
    assert!(
        done.refused.is_empty() && done.consulted.is_empty() && done.unlisted.is_empty(),
        "HTML project resolution reports no refusals, consulted, or unlisted paths"
    );
    let linked_project = LinkedProject::new(reader, QuietKit);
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
            Ok(if connection.name().as_ref() == "html" {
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
    let mut registrar = CaptureRegistrar {
        trees: ryo_language::testing::trees::factory::new(QuietKit),
    };
    let dependencies = || ProjectDependencies {
        files: ryo_language::factory::new(QuietKit).files(),
        context: ryo_language::factory::new(QuietKit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&registrar.trees).clone();
    let selected = ryo_language::factory::new(WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: SourceTextService::owned(observer),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: BaseRoles {
                links: TargetsService,
                base: TargetResolutionService::owned(observer),
            },
        },
    })
    .registration();
    let name = crate::factory::new(QuietKit, selected, dictionaries, &mut registrar)?;
    Ok(if name.as_ref() == "html" {
        "html"
    } else {
        "other"
    })
}
