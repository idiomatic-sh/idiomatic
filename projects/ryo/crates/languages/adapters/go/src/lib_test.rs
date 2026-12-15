//! Crate-level smoke tests for `ryo_go::factory::new` and `GoPoint`.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::{Expected, OracleRows, QuietKit, Shape};
use crate::fixtures::decode::Cell;
use crate::fixtures::reading;
use crate::types::GoPoint;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    Catalog as _, CatalogMembership, CatalogService, CellsService, Defines, DiagnosticRowsService,
    Dictionaries, FileTrees, FixedNamesError, Function, Instruments, LanguageBuild, LanguageName,
    LanguageRegistration, NumberedWalk, PointName, ProjectDependencies, ProjectEngine,
    ProjectInputsServicePort as _, RegistrationServicePort, RelationsItem, Resolves, Scope,
    SourceTextService, StringLiteral, SymbolTableService, TermsService, TextRoles,
    WalkFactoryServicePort, WalkSelection,
};
use std::collections::BTreeSet;
use std::path::Path;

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
    /// Maps every `GoPoint` variant into its exact `PointName`.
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
        expect: Expect::Value("go"),
    },
    Case {
        name: CaseName("register_binds_concrete_walk_and_project"),
        word: Word::Succeeds,
        input: || Scenario::Registered,
        expect: Expect::Value("go"),
    },
    Case {
        name: CaseName("go_point_names_match_contract"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value("go.walk.syntax,go.walk.finished,go.walk.tree"),
    },
    Case {
        name: CaseName("expected_fixtures_cover_all_23_relations"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value("23"),
    },
];

/// Compare every decoded cell against the hand-written rows for this fixture.
fn check_lookup<R>(expected: &[Expected], path: &str, source: &str)
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let sample = reading::new(QuietKit, QuietKit).reading::<R>(path, source);
    let rows = reading::reading::<R>(&sample, path, source);
    let file = Cell::File(path.to_owned());
    let reference = expected
        .iter()
        .find(|fixture| fixture.rows.iter().any(|row| row.contains(&file)))
        .expect("missing lookup fixture");
    let relation = <&str>::from(CatalogService.name(R::relation())).replace('-', "_");
    assert_eq!(reference.relation, relation, "{path}");
    assert_eq!(rows, reference.rows, "{path}");
}

/// Runs one crate-boundary scenario without leaking heap allocations.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = crate::fixtures::contracts::linked()?;
            Ok(if connection.name().as_ref() == "go" {
                "go"
            } else {
                "other"
            })
        }
        Scenario::Registered => registered(),
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(GoPoint::Syntax)) == "go.walk.syntax"
                && <&str>::from(PointName::from(GoPoint::Finished)) == "go.walk.finished"
                && <&str>::from(PointName::from(GoPoint::Tree)) == "go.walk.tree";
            Ok(if exact {
                "go.walk.syntax,go.walk.finished,go.walk.tree"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            check_lookup::<Defines>(
                &fixtures.relations,
                "fields/input.go",
                include_str!("../tests/fixtures/relations/fields/input.go"),
            );
            check_lookup::<Scope>(
                &fixtures.relations,
                "scope_lookup/input.go",
                include_str!("../tests/fixtures/relations/scope_lookup/input.go"),
            );
            check_lookup::<Function>(
                &fixtures.relations,
                "signature_lookup/input.go",
                include_str!("../tests/fixtures/relations/signature_lookup/input.go"),
            );
            check_lookup::<Resolves>(
                &fixtures.relations,
                "spec_lookup/input.go",
                include_str!("../tests/fixtures/relations/spec_lookup/input.go"),
            );
            check_lookup::<StringLiteral>(
                &fixtures.relations,
                "string_token/input.go",
                include_str!("../tests/fixtures/relations/string_token/input.go"),
            );
            let sample = std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/relations/function/input.go"),
            )
            .expect("function fixture must be readable");
            let shape_children = match fixtures.shape {
                Some(Shape::Standard(walk)) => walk(&sample).children.len(),
                None => 0,
            };
            let oracle_reports = fixtures
                .oracle
                .map_or(0, |oracle| oracle(&sample, &OracleRows(Vec::new())).len());
            let valid = shape_children > 0
                && oracle_reports > 0
                && !fixtures.kinds.is_empty()
                && !fixtures.manifests.is_empty()
                && !fixtures.unfilled.is_empty()
                && fixtures.relations.len() == 28
                && fixtures
                    .relations
                    .iter()
                    .map(|fixture| fixture.relation)
                    .collect::<BTreeSet<_>>()
                    .len()
                    == 23;
            Ok(if valid { "23" } else { "other" })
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
            relations: TermsService,
        },
    })
    .registration();
    let name = crate::factory::new(QuietKit, selected, dictionaries, &mut registrar)?;
    Ok(if name.as_ref() == "go" { "go" } else { "other" })
}
