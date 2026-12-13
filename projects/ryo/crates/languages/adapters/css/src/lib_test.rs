//! Crate-level smoke tests for `ryo_css::linked`, `ryo_css::register`, `CssPoint`, and fixtures.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::types::CssPoint;
use crate::{linked, register};
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, Catalog as _, CatalogService, Coverage, FixedNamesError, Instruments,
    LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk, PointName, ProjectEngine,
};
use std::sync::{Arc, Mutex};

/// Test registrar verifying that `register` passes concrete walk and project implementations.
struct CaptureRegistrar;

impl<I: Instruments> LanguageRegistration<I> for CaptureRegistrar {
    type Registered = LanguageName;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        _build: LanguageBuild,
        _walk: NumberedWalk<W, I, D>,
        _project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        name
    }
}

/// Scenarios exercising the crate's public boundary.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked(QuietKit)` and confirms its fixed vocabulary succeeds.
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
            let connection = linked(QuietKit)?;
            Ok(if connection.name().as_ref() == "css" {
                "css"
            } else {
                "other"
            })
        }
        Scenario::Registered => {
            let mut registrar = CaptureRegistrar;
            let name = register(
                QuietKit,
                ryo_language::DictionaryFactory::new(QuietKit),
                &mut registrar,
            )?;
            Ok(if name.as_ref() == "css" {
                "css"
            } else {
                "other"
            })
        }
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
            let connection = linked(QuietKit)?;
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
    run(CASES, Word::Succeeds, subject);
}

/// Records the tokens handed to the root's URL policy by the parser.
#[derive(Clone)]
struct RecordingTargets(Arc<Mutex<Vec<String>>>);

impl ryo_language::Targets for RecordingTargets {
    fn reach_of(&self, written: ryo_language::WrittenTarget<'_>) -> ryo_language::TargetReach {
        self.0
            .lock()
            .expect("recorded URL tokens")
            .push(<&str>::from(written.0).to_owned());
        ryo_language::TargetsService.reach_of(written)
    }

    fn resolve_target(
        &self,
        located: ryo_language::SourcePath<'_>,
        written: ryo_language::WrittenTarget<'_>,
    ) -> ryo_language::ResolvedTarget {
        ryo_language::TargetsService.resolve_target(located, written)
    }
}

/// A separate source-reader kit distinguishes the injected reader from a local default.
#[derive(Clone, Default)]
struct PrefixReads(Arc<Mutex<Vec<u64>>>);

impl Instruments for PrefixReads {
    type Start = ();
    fn enter(&self, point: PointName) {
        assert_eq!(<&str>::from(point), "language.source.prefix");
    }
    fn leave(&self, (): Self::Start, counts: &[ryo_language::MeasurementCount]) {
        let [bytes] = counts else {
            panic!("expected a byte count")
        };
        self.0
            .lock()
            .expect("prefix reads")
            .push(u64::from(bytes.value));
    }
    fn outcome(&self, _point: PointName, _outcome: ryo_language::OutcomeName) {}
}

#[test]
fn selected_readers_handle_source_import_and_both_url_forms() {
    let policy = RecordingTargets(Arc::default());
    let reads = PrefixReads::default();
    let walk = crate::walk_with(
        QuietKit,
        policy.clone(),
        ryo_language::SourceTextService::owned(reads.clone()),
    );
    let source = br#"@import "base.css"; a { background: url(img.svg), url("bg.png"); }"#;
    let relation = ryo_language::Relation::Reference;
    let summary = crate::inbound::use_cases::walk::fixtures::fill_with(
        &walk,
        ryo_language::SourcePath::from("assets/main.css"),
        crate::outbound::syntax::types::SyntaxSource(source),
        relation,
        crate::inbound::use_cases::walk::fixtures::all_columns(ryo_language::Count::from(
            CatalogService.kinds(relation).len(),
        )),
    )
    .expect("fill CSS references");
    assert_eq!(summary.row_count, 2);
    assert_eq!(
        reads.0.lock().expect("prefix reads").as_slice(),
        [u64::try_from(source.len()).expect("source length")]
    );
    assert_eq!(
        policy.0.lock().expect("recorded URL tokens").as_slice(),
        ["base.css", "img.svg", "bg.png"]
    );
}
