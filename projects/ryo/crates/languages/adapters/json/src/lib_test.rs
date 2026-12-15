//! Crate-level smoke tests for `ryo_json::factory::new`, `JsonPoint`, and
//! fixture/contract wiring.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::fixtures::contracts::project;
use crate::fixtures::reading as fixtures_reading;
use crate::types::JsonPoint;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    CellsService, Comment, DiagnosticRowsService, Dictionaries, Entry, FileTrees, FixedNamesError,
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, Mapping, NumberedWalk,
    PointName, ProjectDependencies, ProjectEngine, ProjectInputsServicePort as _,
    RegistrationServicePort, SequenceElement, SourceLocation, SourceTextService, StringLiteral,
    SymbolTableService, SyntaxError, TextRoles, WalkFactoryServicePort, WalkSelection,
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

/// Scenarios exercising the crate's public boundary and test fixtures.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked()` and confirms its fixed vocabulary succeeds.
    Linked,
    /// Registers the concrete walk and project with the selected dictionary factory.
    Registered,
    /// Maps every `JsonPoint` variant into its exact `PointName`.
    Points,
    /// Builds the crate's typed fixtures set, exercises `reading`, `project`, and item contracts.
    Fixtures,
}

/// Crate boundary test table.
const CASES: &[Case<Scenario, &'static str, FixedNamesError>] = &[
    Case {
        name: CaseName("linked_links_the_language"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value("json"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("json"),
    },
    Case {
        name: CaseName("json_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("json.walk.syntax,json.walk.finished"),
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
            Ok(if connection.name().as_ref() == "json" {
                "json"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(JsonPoint::WalkSyntax)) == "json.walk.syntax"
                && <&str>::from(PointName::from(JsonPoint::WalkFinished)) == "json.walk.finished";
            Ok(if exact {
                "json.walk.syntax,json.walk.finished"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            contract::check::<Comment>(&fixtures_reading::reading::<Comment>("// a\n{}"));
            contract::check::<Entry>(&fixtures_reading::reading::<Entry>(r#"{"key":1}"#));
            contract::check::<Mapping>(&fixtures_reading::reading::<Mapping>("{}"));
            contract::check::<SequenceElement>(&fixtures_reading::reading::<SequenceElement>(
                "[0]",
            ));
            contract::check::<SourceLocation>(&fixtures_reading::reading::<SourceLocation>("{}"));
            contract::check::<StringLiteral>(&fixtures_reading::reading::<StringLiteral>(
                r#""text""#,
            ));
            contract::check::<SyntaxError>(&fixtures_reading::reading::<SyntaxError>("["));
            assert!(
                project().manifests().is_empty(),
                "JSON project contract must declare no manifests"
            );
            let fixtures = crate::fixtures::expected();
            let shape_ok = match fixtures.shape {
                Some(Shape::Walk(walk)) => !walk("{\"a\": 1}").children.is_empty(),
                None => false,
            };
            let oracle_ok = fixtures
                .oracle
                .is_some_and(|oracle| !oracle("{\"a\": \"v\"}", &OracleRows::default()).is_empty());
            assert!(
                shape_ok,
                "library walk shape fixture must parse JSON object"
            );
            assert!(
                oracle_ok,
                "serde_json oracle fixture must flag missing rows"
            );
            assert_eq!(
                fixtures.kinds.len(),
                19,
                "all 19 JSON kinds must have samples"
            );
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
            relations: ryo_language::factory::new(observer).decoded(),
        },
    })
    .registration();
    let name = crate::factory::new(QuietKit, selected, dictionaries, &mut registrar)?;
    Ok(if name.as_ref() == "json" {
        "json"
    } else {
        "other"
    })
}
