//! Crate-level smoke tests for `ryo_css::factory::new`, `CssPoint`, and fixtures.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::types::CssPoint;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    AbsenceCause, Catalog as _, CatalogService, CellsService, Coverage, DiagnosticRowsService,
    Dictionaries, FileTrees, FixedNamesError, Instruments, LanguageBuild, LanguageName,
    LanguageRegistration, NumberedWalk, PointName, ProjectDependencies, ProjectEngine,
    ProjectInputsServicePort as _, RegistrationServicePort, SourceTextService, SymbolTableService,
    TargetRoles, TargetsService, Terms, TermsService, TextRoles, WalkFactoryServicePort,
    WalkSelection,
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
            Ok(if connection.name().as_ref() == "css" {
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
            let project = connection.project();
            let absent_count = CatalogService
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
            relations: TargetRoles {
                targets: TargetsService,
                unknown_symbol: |reason| Terms::unknown_symbol(&TermsService, reason),
            },
        },
    })
    .registration();
    let name = crate::factory::new(QuietKit, selected, dictionaries, &mut registrar)?;
    Ok(if name.as_ref() == "css" {
        "css"
    } else {
        "other"
    })
}
