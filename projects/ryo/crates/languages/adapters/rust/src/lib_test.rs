//! Crate-level smoke tests for `ryo_rust::factory::new` and `RustPoint`.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::types::RustPoint;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    BuildersService, CellsService, Dictionaries, ElementReadsService, ExpansionMarksService,
    ExpansionRoles, FileTrees, FixedNamesError, Instruments, LanguageBuild, LanguageName,
    LanguageRegistration, NamesService, NumberedWalk, PointName, ProjectDependencies,
    ProjectEngine, ProjectInputsServicePort as _, RegistrationServicePort, ShapesService,
    SymbolTableService, TextRoles, WalkFactoryServicePort, WalkSelection,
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
            Ok(if connection.name().as_ref() == "rust" {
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
            source: (),
            diagnostics: (),
            relations: ExpansionRoles {
                elements: ElementReadsService,
                decoded: ryo_language::factory::new(observer).decoded(),
                symbols: SymbolTableService,
                names: NamesService,
                builders: BuildersService,
                expansion_marks: ExpansionMarksService,
                shapes: ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    let name = crate::factory::new(QuietKit, selected, dictionaries, &mut registrar)?;
    Ok(if name.as_ref() == "rust" {
        "rust"
    } else {
        "other"
    })
}
