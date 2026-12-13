//! Crate-level smoke tests for `ryo_go::linked`, `ryo_go::register`, and `GoPoint`.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::{GoPoint, linked, register};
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

/// Runs one crate-boundary scenario without leaking heap allocations.
fn subject(scenario: Scenario) -> Result<&'static str, FixedNamesError> {
    match scenario {
        Scenario::Linked => {
            let connection = linked(QuietKit)?;
            Ok(if connection.name().as_ref() == "go" {
                "go"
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
            Ok(if name.as_ref() == "go" { "go" } else { "other" })
        }
        Scenario::Points => {
            let exact = <&str>::from(PointName::from(GoPoint::WalkSyntax)) == "go.walk.syntax"
                && <&str>::from(PointName::from(GoPoint::WalkFinished)) == "go.walk.finished"
                && <&str>::from(PointName::from(GoPoint::WalkTree)) == "go.walk.tree";
            Ok(if exact {
                "go.walk.syntax,go.walk.finished,go.walk.tree"
            } else {
                "mismatch"
            })
        }
        Scenario::Fixtures => {
            let fixtures = crate::fixtures::expected();
            let sample = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/relations/function/input.go"),
            )
            .expect("function fixture must be readable");
            let shape_children = match fixtures.shape {
                Some(crate::fixtures::contract::Shape::Standard(walk)) => {
                    walk(&sample).children.len()
                }
                None => 0,
            };
            let oracle_reports = fixtures.oracle.map_or(0, |oracle| {
                oracle(&sample, &crate::fixtures::contract::OracleRows(Vec::new())).len()
            });
            let valid = shape_children > 0
                && oracle_reports > 0
                && !fixtures.kinds.is_empty()
                && !fixtures.manifests.is_empty()
                && !fixtures.unfilled.is_empty()
                && fixtures.relations.len() == 23;
            Ok(if valid { "23" } else { "other" })
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

use crate::domain::literals::{
    interface::Literals,
    types::{StringOccurrence, Unquoted, Written},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// An alternate decoder that rewrites a specific import on both routes.
#[derive(Clone, Default)]
struct Redirect {
    /// Count spellings delivered to this instance across cloned readers.
    spellings: Arc<AtomicUsize>,
}

impl Literals for Redirect {
    fn unquoted<'a>(&self, literal: Written<'a>) -> Option<Unquoted<'a>> {
        let _previous = self.spellings.fetch_add(1, Ordering::Relaxed);
        (literal.0 == r#""fmt""#).then_some(Unquoted(std::borrow::Cow::Borrowed("internal/log")))
    }
    fn decode_strings<'s>(
        &self,
        strings: impl Iterator<Item = StringOccurrence<'s>>,
        mut emit: impl FnMut(ryo_language::Position, Option<Unquoted<'s>>),
    ) {
        for occurrence in strings {
            emit(occurrence.at, self.unquoted(occurrence.literal));
        }
    }
}

#[test]
fn selected_literal_reader_reaches_notes_and_both_import_projections() {
    use crate::inbound::use_cases::walk::fixtures::{all_columns, fill_with};
    use crate::outbound::notes::interface::NotesOutboundPort as _;
    use crate::outbound::syntax::types::SyntaxSource;
    use ryo_language::{Count, Relation, RelationsItem as _, SourcePath};
    let decoder = Redirect::default();
    let walk = crate::walk_over(QuietKit, decoder.clone());
    let source = "package p\nimport \"fmt\"\n";
    let bytes = crate::fixtures::projects::notes_from(&walk, "p.go", source);
    let note = crate::postcard(QuietKit).note_in(bytes.as_slice());
    assert_eq!(
        note.as_ref()
            .ok()
            .and_then(|n| n.imports.first())
            .map(|i| i.path.0.as_ref()),
        Some("internal/log")
    );
    assert_eq!(decoder.spellings.load(Ordering::Relaxed), 1);
    for (relation, columns, expected) in [
        (
            Relation::StaticImport,
            ryo_language::StaticImport::columns().len(),
            2,
        ),
        (
            Relation::StringLiteral,
            ryo_language::StringLiteral::columns().len(),
            3,
        ),
    ] {
        let answer = fill_with(
            &walk,
            SourcePath::from("p.go"),
            SyntaxSource(source.as_bytes()),
            relation,
            all_columns(Count::from(columns)),
        );
        assert_eq!(
            answer
                .as_ref()
                .map(|summary| usize::from(summary.rows))
                .ok(),
            Some(1)
        );
        assert_eq!(decoder.spellings.load(Ordering::Relaxed), expected);
    }
}

#[test]
fn vocabulary_field_codes_agree_with_the_selected_relation_readers() {
    use crate::domain::relations::interface::ReadRoles as _;
    use crate::domain::roles::interface::Roles as _;
    use ryo_language::{FillDispatch as _, Fillers as _};

    let walk = crate::build_walk(QuietKit);
    let names = walk.vocabulary();
    let roles = walk.ports.fills.readers().roles();
    let expected = roles
        .fields()
        .map(|field| roles.field_name(field))
        .collect::<Vec<_>>();
    assert_eq!(names.fields.0, expected);
    assert_eq!(names.fixed.0.len(), 0, "Go declares no fixed names");
}
