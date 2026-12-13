//! Crate-level smoke tests for `ryo_rust::linked`, `ryo_rust::register`, and `RustPoint`.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::{RustPoint, linked, register};
use ryo_language::Connected as _;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    FixedNamesError, Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk,
    PointName, ProjectEngine,
};

/// Test registrar verifying that `register` passes concrete walk and project implementations.
struct CaptureRegistrar;

impl<I: Instruments> LanguageRegistration<I> for CaptureRegistrar {
    type Registered = LanguageName;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        _build: LanguageBuild,
        _walk: NumberedWalk<W, I, D>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        verify_manifest_routes(&project);
        name
    }
}

/// Exercise the same supplied workspace through both public registration paths.
/// A renamed dependency requests crate-name normalization during source linking.
fn verify_manifest_routes<P>(project: &P)
where
    P: ProjectEngine + ?Sized,
{
    use crate::fixtures::{
        contract::Collect,
        project::{linked as linked_files, manifest, with_request},
    };
    use ryo_language::{Relation, Repository, Symbols};
    let manifests = [
        manifest("Cargo.toml", "[workspace]\nmembers = ['a', 'b']"),
        manifest(
            "a/Cargo.toml",
            "[package]\nname = 'a'\n[dependencies]\nrenamed-b = { package = 'b', path = '../b' }",
        ),
        manifest("b/Cargo.toml", "[package]\nname = 'b'"),
    ];
    let (mut notes, mut files) = linked_files();
    files.push(ryo_language::FilePath::from("b/src/lib.rs".to_owned()));
    notes.push(ryo_language::Bytes::default());
    let wanted = [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::FilePackage,
        Relation::SourceDependency,
        Relation::AnalyzedSource,
    ];
    let mut out = Collect::default();
    let workspace = with_request(
        &manifests,
        &notes,
        &files,
        Relation::PackageDependency,
        |request| {
            let given = ryo_language::ProjectRequest {
                repository: Repository::Given,
                wanted: &wanted,
                ..*request
            };
            project.project(&given, &mut Symbols::default(), &mut out)
        },
    )
    .expect("read the supplied workspace");
    assert_eq!(workspace.refused.len(), 0);
    for (relation, count) in wanted.into_iter().zip([1, 2, 7, 1, 3]) {
        assert_eq!(
            out.by_relation.get(&relation).map(Vec::len),
            Some(count),
            "{relation:?}"
        );
    }
    let broken = [manifest("Cargo.toml", "[package\nbroken")];
    let mut diagnostics = Collect::default();
    let refused = with_request(
        &broken,
        &notes[..1],
        &files[..1],
        Relation::ManifestDiagnostic,
        |request| {
            let given = ryo_language::ProjectRequest {
                repository: Repository::Given,
                ..*request
            };
            project.project(&given, &mut Symbols::default(), &mut diagnostics)
        },
    )
    .expect("report the malformed manifest");
    assert_eq!(refused.refused.len(), 1);
    assert_eq!(
        diagnostics
            .by_relation
            .get(&Relation::ManifestDiagnostic)
            .map(Vec::len),
        Some(1)
    );
}

/// Check that each newly observed project operation runs on the provider's recorder.
fn registered_points() -> Result<(), FixedNamesError> {
    use crate::inbound::use_cases::walk::fixtures::CountingKit;
    use std::sync::atomic::Ordering;
    for point in [
        "ryo_rust::inbound::use_cases::walk::service::vocabulary",
        "ryo_rust::domain::dependencies::service::DependenciesService.exactness",
        "ryo_rust::domain::links::service::LinksService.declared_in",
        "ryo_rust::domain::packages::service::PackagesService.named",
        "ryo_rust::domain::paths::service::PathsService.entries_among",
        "ryo_rust::domain::rust_targets::service::RustTargetsService.crate_name",
    ] {
        let kit = CountingKit {
            point: Some(point.into()),
            ..CountingKit::default()
        };
        let name = register(
            kit.clone(),
            ryo_language::DictionaryFactory::new(kit.clone()),
            &mut CaptureRegistrar,
        )?;
        assert_eq!(name.as_ref(), "rust");
        let entries = kit.enters.load(Ordering::Relaxed);
        assert!(entries > 0, "missing {point}");
        assert_eq!(
            kit.leaves.load(Ordering::Relaxed),
            entries,
            "unbalanced {point}"
        );
    }
    Ok(())
}

/// Scenarios exercising the crate's public boundary.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked(QuietKit)` and confirms its fixed vocabulary succeeds.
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
        expect: Expect::Value("25"),
    },
];

/// Runs one crate-boundary scenario without leaking heap allocations.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = linked(QuietKit)?;
            verify_manifest_routes(connection.project());
            Ok(if connection.name().as_ref() == "rust" {
                "rust"
            } else {
                "other"
            })
        }
        Scenario::Registered => {
            registered_points()?;
            Ok("rust")
        }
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
                Some(crate::fixtures::contract::Shape::Walk(walk)) => {
                    !walk("fn f() {}").children.is_empty()
                }
                None => false,
            };
            let oracle_ok = fixtures.oracle.is_some_and(|oracle| {
                !oracle(
                    "fn f() {}",
                    &crate::fixtures::contract::OracleRows(Vec::new()),
                )
                .is_empty()
            });
            assert!(shape_ok, "library walk shape fixture must parse fn f()");
            assert!(oracle_ok, "oracle fixture must find fn f()");
            assert!(!fixtures.kinds.is_empty(), "kind samples must be present");
            assert!(
                !fixtures.manifests.is_empty(),
                "manifest fixtures must be present"
            );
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
    run(CASES, Word::Succeeds, subject);
}
