//! Behavioral tests for the JSON `walk` use case: kind count, vocabulary alignment, spelling,
//! recognition, coverage, demand handling, unsupported named relations, and declined paths.

use super::fixtures::{FillProbe, FillSummary, UnsupportedNamedVisitor, all_columns};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::JsonScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{selected_walk, walk};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, Count, Coverage, Demand, FactAnswer, FieldRequest, FileId,
    FileRelation, FillExtent, Fillers, Flag, LanguageNaming, NoteRequest, Recognition, Relation,
    SourcePath, Symbols, TextCarriage, VisitRequest, WalkError, WalkRequest, WordRequest,
};
use strum::IntoEnumIterator as _;

/// Scenarios exercised against JSON's `WalkUseCase` and `Fillers`.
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

/// Reads `vocabulary()` for a concrete `Fillers`.
fn vocabulary_of<W>(walk: &W) -> ryo_language::WalkVocabulary
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.vocabulary()
}

/// Reads `spells()` for a concrete `Fillers`.
fn spells_of<W>(walk: &W, kind: ryo_language::KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.spells(kind)
}

/// Reads `coverage()` for a concrete `Fillers`.
fn coverage_of<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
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
    W: WalkProviderServicePort<Instruments = QuietKit, Scratch = JsonScratch>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.json"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"{\"a\": 1}".as_slice()),
        fields: FieldRequest::Wanted,
    };
    let mut scratch = JsonScratch::default();
    let mut file_tree =
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
    let mut visitor = UnsupportedNamedVisitor {
        worker: instance,
        unknown: FileRelation {
            name: ryo_language::name_ref_literal(b"not-a-json-relation"),
            columns: &[],
        },
        unsupported: Flag::Lowered,
    };
    ryo_language::walk::factory::new(instance, &mut tree, &mut scratch, &mut visitor)
        .walk(request)?;
    Ok(if visitor.unsupported == Flag::Raised {
        "unsupported"
    } else {
        "unexpected"
    })
}

/// Checks vocabulary alignment, spelling, recognition, and absent coverage on `instance`.
fn check_metadata<W>(instance: &W, given: Given) -> &'static str
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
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
                Kind::from(ryo_language::KindBits::from(kind)) == kind
                    && names
                        .kinds
                        .0
                        .get(usize::from(u16::from(ryo_language::KindBits::from(kind))))
                        == Some(&ryo_language::NameText::from(kind))
            });
            let fields_ok = crate::domain::syntax::types::Field::iter().all(|field| {
                names
                    .fields
                    .0
                    .get(usize::from(u16::from(ryo_language::FieldCode::from(field))))
                    == Some(&ryo_language::NameText::from(field))
            });
            if kinds_ok && fields_ok {
                "aligned"
            } else {
                "mismatch"
            }
        }
        Given::Spells => match (
            spells_of(
                instance,
                ryo_language::KindBits::from(Kind::Token(Token::String)),
            ),
            spells_of(
                instance,
                ryo_language::KindBits::from(Kind::Extra(Extra::LineComment)),
            ),
            spells_of(
                instance,
                ryo_language::KindBits::from(Kind::Node(Node::Object)),
            ),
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
    let instance = walk();
    match given {
        Given::SelectedRecognition => {
            let path = SourcePath::from("selected.probe");
            let selected = selected_walk();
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
            let demand = all_columns(Count::from(14_usize));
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
            let linked =
                crate::fixtures::contracts::linked().map_err(|_fixed| WalkError::Library)?;
            let _reader = linked.walk().open();
            Ok("opened")
        }
        Given::UnsupportedNamed => probe_unsupported_named(&instance),
        Given::DeclinesNonJson => {
            let linked =
                crate::fixtures::contracts::linked().map_err(|_fixed| WalkError::Library)?;
            let mut reader = linked.walk().open();
            let (mut tree, mut symbols) = (
                ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
                Symbols::default(),
            );
            reader.visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("main.rs"),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(b"fn main() {}".as_slice()),
                        fields: FieldRequest::Wanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                },
                &mut tree,
                &mut symbols,
                &mut |_, _| {},
            )?;
            Ok("unexpected")
        }
    }
}

#[test]
fn succeeds() {
    check_worker_capacity_after_reset();
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

fn lazy_places() -> Result<&'static str, WalkError> {
    let visits = super::fixtures::OrdinalPasses::default();
    let walk = crate::factory::build_worker(
        visits.clone(),
        ryo_language::testing::dictionaries::factory::new(visits.clone()),
        crate::domain::language::factory::new(visits.clone()),
    );
    let mut scratch = JsonScratch::default();
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(visits.clone()));
    for source in [br#"{"a":[0]}"#.as_slice(), br#"{"a":1,"b":[2]}"#.as_slice()] {
        let request = WalkRequest {
            path: SourcePath::from("sample.json"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
        };
        let mut writer = ryo_language::writer(&mut tree, Count::from(kind_count_of(&walk)));
        ryo_language::walk::factory::new(
            &walk,
            &mut writer,
            &mut scratch,
            &mut super::fixtures::OrdinalVisitor {
                worker: &walk,
                probe: &visits,
            },
        )
        .walk(request)?;
    }
    Ok("one pass per file")
}

/// Bound the storage retained by the entire worker after an unusually large file.
fn check_worker_capacity_after_reset() {
    use super::use_case::{
        SOFT_CAP_DECODED_BYTES, SOFT_CAP_DECODINGS, SOFT_CAP_MODEL_ITEMS, SOFT_CAP_OPEN,
    };
    use ryo_language::walk::interface::WalkScratch as _;
    let mut scratch = JsonScratch::default();
    scratch
        .parser
        .decodings
        .places
        .reserve(SOFT_CAP_DECODINGS * 8);
    scratch
        .parser
        .decodings
        .text
        .0
        .reserve(SOFT_CAP_DECODED_BYTES * 4);
    scratch.parser.open.reserve(SOFT_CAP_OPEN * 8);
    scratch.model.places.reserve(SOFT_CAP_MODEL_ITEMS * 4);
    scratch.model.line_starts.reserve(SOFT_CAP_MODEL_ITEMS * 4);
    let old_capacity = scratch.parser.decodings.places.capacity();
    scratch.parser.decodings.text.0.push_str("leftover");
    scratch.reset_after_file();
    assert_eq!(
        scratch.parser.decodings,
        crate::domain::file_view::types::Decodings::default()
    );
    assert_eq!(scratch.parser.open.len(), 0);
    // Hash table capacity rounds up to a bucket count.
    assert!(scratch.parser.decodings.places.capacity() < old_capacity);
    assert!(scratch.parser.decodings.text.0.capacity() <= SOFT_CAP_DECODED_BYTES);
    assert!(scratch.parser.open.capacity() <= SOFT_CAP_OPEN);
    assert!(scratch.model.places.capacity() <= SOFT_CAP_MODEL_ITEMS);
    assert!(scratch.model.line_starts.capacity() <= SOFT_CAP_MODEL_ITEMS);
}
