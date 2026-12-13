//! Crate-level smoke tests for `ryo_json::linked`, `ryo_json::register`, `JsonPoint`, and
//! fixture/contract wiring.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::relations::collections::relations::{
    comment::item::CommentItem, entry::item::EntryItem, fixtures::contract::check as check_item,
    mapping::item::MappingItem, sequence_element::item::SequenceElementItem,
    source_location::item::SourceLocationItem, string_literal::item::StringLiteralItem,
    syntax_error::item::SyntaxErrorItem,
};
use crate::fixtures::contract::{OracleRows, QuietKit, Shape};
use crate::fixtures::contracts::project;
use crate::fixtures::reading::reading;
use crate::inbound::use_cases::walk::fixtures::{all_columns, fill_with};
use crate::outbound::syntax::types::SyntaxSource;
use crate::{JsonPoint, linked, register};
use ryo_language::Connected as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Count, Decoded, DecodedText, Elements, Entry, Flag, FloatBits, FloatBuffer, NameText, Position,
    PropertyId, RelationsItem as _, SequenceElement, SourcePath,
};
use ryo_language::{
    FixedNamesError, Instruments, LanguageBuild, LanguageName, LanguageRegistration, NumberedWalk,
    PointName, ProjectEngine,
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

/// Scenarios exercising the crate's public boundary and test fixtures.
#[derive(Clone, Copy)]
enum Scenario {
    /// Links the language via `linked(QuietKit)` and confirms its fixed vocabulary succeeds.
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
            let connection = linked(QuietKit)?;
            Ok(if connection.name().as_ref() == "json" {
                "json"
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
            Ok(if name.as_ref() == "json" {
                "json"
            } else {
                "other"
            })
        }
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
            check_item::<CommentItem<QuietKit>>(&reading::<CommentItem<QuietKit>>("// a\n{}"));
            check_item::<EntryItem<QuietKit>>(&reading::<EntryItem<QuietKit>>(r#"{"key":1}"#));
            check_item::<MappingItem<QuietKit>>(&reading::<MappingItem<QuietKit>>("{}"));
            check_item::<SequenceElementItem<QuietKit>>(&reading::<SequenceElementItem<QuietKit>>(
                "[0]",
            ));
            check_item::<SourceLocationItem<QuietKit>>(&reading::<SourceLocationItem<QuietKit>>(
                "{}",
            ));
            check_item::<StringLiteralItem<QuietKit>>(&reading::<StringLiteralItem<QuietKit>>(
                r#""text""#,
            ));
            check_item::<SyntaxErrorItem<QuietKit>>(&reading::<SyntaxErrorItem<QuietKit>>("["));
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
    run(CASES, Word::Succeeds, subject);
}

/// Captures each float spelling requested by a production relation.
struct RecordingDecoder<D> {
    /// Decoder providing the normal JSON number spelling.
    inner: D,
    /// Formatted floats in request order.
    seen: Arc<Mutex<Vec<String>>>,
}

impl<D: Decoded> Decoded for RecordingDecoder<D> {
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b> {
        let text = self.inner.binary64_text(bits, buffer);
        self.seen
            .lock()
            .expect("float spellings")
            .push(<&str>::from(text).to_owned());
        text
    }

    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e> {
        self.inner.decoded_at(elements, at)
    }

    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        self.inner.exact_digits(written, bits)
    }

    fn property_at<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
        property: PropertyId,
    ) -> DecodedText<'e> {
        self.inner.property_at(elements, at, property)
    }
}

#[test]
fn selected_decoder_formats_object_and_array_floats() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let decoder = RecordingDecoder {
        inner: ryo_language::DecodedService,
        seen: Arc::clone(&seen),
    };
    let walk = crate::walk_with(QuietKit, decoder, crate::SyntaxService::new(QuietKit));
    for (relation, columns, spelling) in [
        (Entry::relation(), Entry::columns().len(), "1000.0"),
        (
            SequenceElement::relation(),
            SequenceElement::columns().len(),
            "-0.5",
        ),
    ] {
        let summary = fill_with(
            &walk,
            SourcePath::from("values.json"),
            SyntaxSource(br#"{"limit":1e3,"samples":[7,-0.5]}"#),
            relation,
            &all_columns(Count::from(columns)),
        )
        .expect("walk and fill JSON values");
        assert_eq!(summary.rows, Count::from(2_usize));
        let mut calls = seen.lock().expect("float spellings");
        assert_eq!(calls.as_slice(), [spelling]);
        calls.clear();
    }
}

use crate::domain::syntax::interface::Syntax;
use crate::domain::syntax::types::{Field, Kind};

/// Changes field codes and excludes string values from entry projection.
#[derive(Clone)]
struct GrammarProbe {
    /// Production grammar for kind names and field classification.
    grammar: crate::SyntaxService<QuietKit>,
}

impl Syntax for GrammarProbe {
    fn names(&self) -> ryo_language::WalkKinds {
        self.grammar.names()
    }
    fn field_name(&self, field: Field) -> NameText<'static> {
        if field == Field::Value {
            NameText::from("selected-value")
        } else {
            self.grammar.field_name(field)
        }
    }
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode {
        // Give every role a distinct replacement code, including the document root.
        let code = match field {
            Field::Name => 0_u16,
            Field::Value => 1_u16,
            Field::None => 2_u16,
        };
        ryo_language::field_code_from_le_bytes(code.to_le_bytes())
    }

    fn is_value(&self, kind: Kind) -> crate::domain::syntax::types::Valueness {
        if kind == Kind::Token(crate::domain::tokens::types::Token::String) {
            return crate::domain::syntax::types::Valueness::Other;
        }
        self.grammar.is_value(kind)
    }
}

#[test]
fn selected_grammar_reaches_the_vocabulary_and_walk() -> Result<(), ryo_language::WalkError> {
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::service::{kind_bits, kind_name, kind_of, kinds};
    use crate::domain::tokens::types::Token;
    use crate::outbound::syntax::fixtures::contract::with_table;
    use ryo_language::Fillers as _;
    use ryo_language::TreeRead as _;

    let grammar = GrammarProbe {
        grammar: crate::SyntaxService::new(QuietKit),
    };
    let walk = crate::walk_with(QuietKit, ryo_language::DecodedService, grammar.clone());
    let names = walk.vocabulary();
    crate::fixtures::contracts::check_field_codes(&grammar, &names.fields);
    assert_eq!(names.kinds.0.len(), kinds().count());
    for kind in kinds() {
        let code = usize::from(u16::from(kind_bits(kind)));
        assert_eq!(names.kinds.0.get(code), Some(&kind_name(kind)));
    }
    assert_eq!(
        names.fields.0,
        ["name", "selected-value", "none"].map(NameText::from),
        "the walk must use the selected field names in numeric order"
    );
    assert_eq!(names.fixed.0.len(), 0, "no fixed names");
    let result = fill_with(
        &walk,
        SourcePath::from("values.json"),
        SyntaxSource(br#"{"n":7,"label":"ignored"}"#),
        Entry::relation(),
        &all_columns(Count::from(Entry::columns().len())),
    )?;
    assert_eq!(
        usize::from(result.rows),
        1,
        "only the numeric member is a value"
    );

    let elements = fill_with(
        &walk,
        SourcePath::from("values.json"),
        SyntaxSource(b"[7]"),
        SequenceElement::relation(),
        &all_columns(Count::from(SequenceElement::columns().len())),
    )?;
    assert_eq!(usize::from(elements.rows), 1, "one populated array element");

    // Inspect the stored codes from the document root through each child.
    with_table(
        &walk.ports.syntax,
        r#"{"n":7,"label":"ignored"}"#,
        crate::domain::syntax::types::Dialect::Strict,
        |tree| {
            let expected = [
                (Kind::Node(Node::JsonText), 2_u16),
                (Kind::Node(Node::Object), 1_u16),
                (Kind::Node(Node::Member), 2_u16),
                (Kind::Node(Node::Member), 2_u16),
                (Kind::Token(Token::BeginObject), 2_u16),
                (Kind::Token(Token::String), 0_u16),
                (Kind::Token(Token::NameSeparator), 2_u16),
                (Kind::Token(Token::Number), 1_u16),
                (Kind::Token(Token::ValueSeparator), 2_u16),
                (Kind::Token(Token::String), 0_u16),
                (Kind::Token(Token::NameSeparator), 2_u16),
                (Kind::Token(Token::String), 2_u16),
                (Kind::Token(Token::EndObject), 2_u16),
            ];
            assert_eq!(usize::from(tree.element_count()), expected.len());
            for (raw, (kind, code)) in (0_u32..).zip(expected) {
                let at = Position::from(raw);
                assert_eq!(kind_of(tree.kind_of(at)), kind, "kind at {raw}");
                assert_eq!(
                    u16::from(tree.field_of(at)),
                    code,
                    "field at {raw} ({kind:?})"
                );
            }
        },
    );
    Ok(())
}
