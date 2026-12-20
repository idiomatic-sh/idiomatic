//! Behavioral tests for the JSON `walk` use case: kind count, vocabulary alignment, spelling,
//! recognition, coverage, demand handling, unsupported named relations, and declined paths.
use super::fixtures;
use super::fixtures::{
    FillProbe, FillSummary, OrdinalPasses, OrdinalVisitor, UnsupportedNamedVisitor,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::lib_test::observe::Observe as _;
use ryo_language::AbsenceCause;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::KindBits;
use ryo_language::NameRef;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use strum::IntoEnumIterator as _;

/// Scenarios exercised against JSON's `WalkUseCase` and `FillersServicePort`.
#[derive(Clone, Copy)]
enum Given {
    /// The caller can select a file that the native language would skip.
    SelectedRecognition,
    /// Model passes needed for multiple fills in one visit.
    LazyPlaces,
    /// Verifies `KIND_COUNT` equals JSON's 19 grammar kinds (4 nodes + 12 tokens + 3 extras).
    KindCount,
    /// Verifies every kind and field appears at its exact numeric code in `vocabulary()`.
    Vocabulary,
    /// Verifies tokens and extras carry text while nodes omit text.
    Spells,
    /// Verifies `.json`/`.jsonc` recognition across `Detected` and `Named`.
    Recognition,
    /// Verifies absent relations report their exact `AbsenceCause`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 14 columns of `entry`.
    DemandColumns,
    /// Verifies `Demand::Exists` answers `Answered(Asked)`.
    DemandExists,
    /// Verifies `linked` hands out a numbered visit reader.
    LinkedNumbered,
    /// Verifies requesting any named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies `walk` declines a non-JSON path under `Detected` with `WalkError::Unsupported`.
    DeclinesNonJson,
}

/// Case input type.
type Input = Given;
/// Case expected value.
type Value = &'static str;
/// Case failure type.
type Failure = WalkError;

/// Behavioral test table for JSON `walk`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_walk_uses_the_injected_recognition_policy"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition,
        expect: Expect::Value("asked,14,1"),
    },
    Case {
        name: CaseName("ordinal_models_are_lazy_and_reused_only_within_one_file"),
        word: Word::Succeeds,
        input: || Given::LazyPlaces,
        expect: Expect::Value("one pass per file"),
    },
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_languages_kinds"),
        word: Word::Succeeds,
        input: || Given::KindCount,
        expect: Expect::Value("19"),
    },
    Case {
        name: CaseName("the_walk_names_each_kind_and_each_field_at_its_code"),
        word: Word::Succeeds,
        input: || Given::Vocabulary,
        expect: Expect::Value("aligned"),
    },
    Case {
        name: CaseName("tokens_and_extras_spell_text_and_nodes_omit_it"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,carries,omitted"),
    },
    Case {
        name: CaseName("json_paths_are_recognized_and_other_paths_are_declined"),
        word: Word::Succeeds,
        input: || Given::Recognition,
        expect: Expect::Value("reads,reads,declines,declines"),
    },
    Case {
        name: CaseName("absent_relations_report_exact_causes"),
        word: Word::Succeeds,
        input: || Given::CoverageAbsent,
        expect: Expect::Value("not_code,no_such,not_doc,not_yet"),
    },
    Case {
        name: CaseName("demand_columns_fills_entry_and_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandColumns,
        expect: Expect::Value("asked,14,1"),
    },
    Case {
        name: CaseName("demand_exists_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandExists,
        expect: Expect::Value("asked,14,1"),
    },
    Case {
        name: CaseName("the_linked_provider_hands_the_engine_its_numbered_visit"),
        word: Word::Succeeds,
        input: || Given::LinkedNumbered,
        expect: Expect::Value("opened"),
    },
    Case {
        name: CaseName("any_named_relation_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::UnsupportedNamed,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("walk_declines_non_json_detected_path_with_unsupported"),
        word: Word::Refuses,
        input: || Given::DeclinesNonJson,
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// Reads `KIND_COUNT` for a concrete `WalkProviderServicePort`.
fn kind_count_of<W>(_: &W) -> usize
where
    W: WalkProviderServicePort,
{
    usize::from(W::KIND_COUNT)
}

/// Reads `vocabulary()` for a concrete `FillersServicePort`.
fn vocabulary_of<W>(walk: &W) -> WalkVocabulary
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.vocabulary()
}

/// Reads `spells()` for a concrete `FillersServicePort`.
fn spells_of<W>(walk: &W, kind: KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.spells(kind)
}

/// Reads `coverage()` for a concrete `FillersServicePort`.
fn coverage_of<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.coverage(relation)
}

/// Classifies a `FillSummary` into a static label.
fn classify_entry_fill(summary: &FillSummary) -> &'static str {
    match (
        &summary.answer,
        usize::from(summary.columns),
        usize::from(summary.rows),
    ) {
        (FactAnswer::Answered(FillExtent::Asked), 14, 1) => "asked,14,1",
        _ => "unexpected",
    }
}

/// Probes `FactSource::named` for an unsupported named relation.
fn probe_unsupported_named<W>(instance: &W) -> Result<&'static str, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.json"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"{\"a\": 1}".as_slice()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let mut scratch = instance.parser_scratch();
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let tree = TreeRead::writer(&mut file_tree, W::KIND_COUNT);
    let mut visitor = UnsupportedNamedVisitor {
        worker: instance,
        unknown: FileRelation {
            name: NameRef::literal("not-a-json-relation"),
            columns: &[],
        },
        unsupported: Flag::Lowered,
    };
    W::UseCase::from((instance, tree, &mut scratch, &mut visitor)).walk(request)?;
    Ok(if visitor.unsupported == Flag::Raised {
        "unsupported"
    } else {
        "unexpected"
    })
}

/// Checks vocabulary alignment, spelling, recognition, and absent coverage on `instance`.
fn check_metadata<W>(instance: &W, given: Given) -> &'static str
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    match given {
        Given::KindCount => {
            if kind_count_of(instance) == 19 && crate::fixtures::kinds::all().count() == 19 {
                "19"
            } else {
                "mismatch"
            }
        }
        Given::Vocabulary => {
            let names = vocabulary_of(instance);
            let kinds_ok = crate::fixtures::kinds::all().all(|kind| {
                Kind::from(KindBits::from(kind)) == kind
                    && names
                        .kinds
                        .0
                        .get(usize::from(u16::from(KindBits::from(kind))))
                        == Some(&NameText::from(kind))
            });
            let fields_ok = Field::iter().all(|field| {
                names
                    .fields
                    .0
                    .get(usize::from(u16::from(FieldCode::from(field))))
                    == Some(&NameText::from(field))
            });
            if kinds_ok && fields_ok {
                "aligned"
            } else {
                "mismatch"
            }
        }
        Given::Spells => match (
            spells_of(instance, KindBits::from(Kind::Token(Token::String))),
            spells_of(instance, KindBits::from(Kind::Extra(Extra::LineComment))),
            spells_of(instance, KindBits::from(Kind::Node(Node::Object))),
        ) {
            (TextCarriage::Carries, TextCarriage::Carries, TextCarriage::Omitted) => {
                "carries,carries,omitted"
            }
            _ => "unexpected",
        },
        Given::Recognition => match (
            instance.recognizes(SourcePath::from("package.json")),
            instance.recognizes(SourcePath::from("settings.jsonc")),
            instance.recognizes(SourcePath::from("main.rs")),
            instance.recognizes(SourcePath::from("notes.txt")),
        ) {
            (
                Recognition::Reads,
                Recognition::Reads,
                Recognition::Declines,
                Recognition::Declines,
            ) => "reads,reads,declines,declines",
            _ => "unexpected",
        },
        Given::CoverageAbsent => match (
            coverage_of(instance, Relation::Function),
            coverage_of(instance, Relation::Directive),
            coverage_of(instance, Relation::Prose),
            coverage_of(instance, Relation::TokenLink),
        ) {
            (
                Coverage::Absent(AbsenceCause::NotCode),
                Coverage::Absent(AbsenceCause::NoSuchConstruct),
                Coverage::Absent(AbsenceCause::NotADocument),
                Coverage::Absent(AbsenceCause::NotYetRead),
            ) => "not_code,no_such,not_doc,not_yet",
            _ => "unexpected",
        },
        Given::SelectedRecognition
        | Given::LazyPlaces
        | Given::DemandColumns
        | Given::DemandExists
        | Given::LinkedNumbered
        | Given::UnsupportedNamed
        | Given::DeclinesNonJson => "unexpected",
    }
}

/// Executes one JSON `walk` scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = contracts::walk();
    match given {
        Given::SelectedRecognition => {
            let path = SourcePath::from("selected.probe");
            let selected = contracts::selected_walk();
            if instance.recognizes(path) != Recognition::Declines
                || selected.recognizes(path) != Recognition::Reads
            {
                return Ok("unexpected recognition");
            }
            let summary = FillProbe::new(&selected, QuietKit).fill(
                path,
                ByteSlice::from(br#"{"a": 1}"#.as_slice()),
                Relation::Entry,
                &Demand::Exists,
            )?;
            Ok(classify_entry_fill(&summary))
        }
        Given::KindCount
        | Given::Vocabulary
        | Given::Spells
        | Given::Recognition
        | Given::CoverageAbsent => Ok(check_metadata(&instance, given)),
        Given::LazyPlaces => lazy_places(),
        Given::DemandColumns => {
            let demand = fixtures::all_columns(Count::from(14_usize));
            let summary = FillProbe::new(&instance, QuietKit).fill(
                SourcePath::from("sample.json"),
                ByteSlice::from(b"{\"a\": 1}".as_slice()),
                Relation::Entry,
                &demand,
            )?;
            Ok(classify_entry_fill(&summary))
        }
        Given::DemandExists => {
            let summary = FillProbe::new(&instance, QuietKit).fill(
                SourcePath::from("sample.json"),
                ByteSlice::from(b"{\"a\": 1}".as_slice()),
                Relation::Entry,
                &Demand::Exists,
            )?;
            Ok(classify_entry_fill(&summary))
        }
        Given::LinkedNumbered => {
            let linked = contracts::linked().map_err(|_fixed| WalkError::Library)?;
            let _reader = linked.as_ref().walk.as_ref().open();
            Ok("opened")
        }
        Given::UnsupportedNamed => probe_unsupported_named(&instance),
        Given::DeclinesNonJson => {
            let linked = contracts::linked().map_err(|_fixed| WalkError::Library)?;
            let mut reader = linked.as_ref().walk.as_ref().open();
            let mut symbols = Symbols::default();
            reader.visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("main.rs"),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(b"fn main() {}".as_slice()),
                        fields: FieldRequest::Wanted,
                        fills: FillDemand::Unwanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                },
                &mut symbols,
                &mut |_, _| {},
            )?;
            Ok("unexpected")
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

fn lazy_places() -> Result<&'static str, WalkError> {
    let visits = OrdinalPasses::default();
    let walk = contracts::worker(visits.clone(), visits.clone());
    let mut scratch = walk.parser_scratch();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(visits.clone()));
    for source in [br#"{"a":[0]}"#.as_slice(), br#"{"a":1,"b":[2]}"#.as_slice()] {
        let request = WalkRequest {
            path: SourcePath::from("sample.json"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let writer = TreeRead::writer(&mut tree, Count::from(kind_count_of(&walk)));
        invoke(
            &walk,
            writer,
            &mut scratch,
            &mut OrdinalVisitor {
                worker: &walk,
                probe: &visits,
            },
            request,
        )?;
    }
    Ok("one pass per file")
}

fn invoke<W, T, V>(
    walk: &W,
    tree: &mut T,
    scratch: &mut W::Scratch,
    visit: &mut V,
    request: WalkRequest<'_>,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort,
    T: TreeRead,
    V: ParsedVisitServicePort<W>,
{
    W::UseCase::from((walk, tree, scratch, visit)).walk(request)
}
