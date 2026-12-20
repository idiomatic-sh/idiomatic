//! Terms regression cases.
use super::types::{ReasonName, Symbol, UnknownReason};
use crate::catalog::interface::CatalogServicePort as _;
use crate::terms::collections::vocabularies;
use crate::terms::interface::TermsServicePort;
use crate::terms::types::{
    AbsenceCause, DeclarationKind, DeclaredTerm, DependencyKind, MappingKind, ParameterKind,
    Symbol as TermsSymbol, SymbolMeaning, UnknownName, ValueKind, WordBlock, Wordness,
};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_table::table::types::NameText;
use std::panic::Location;
use std::path::Path;

#[test]
fn a_declaration_word_reads_as_its_text() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = terms.term_symbol(DeclarationKind::EnumMember);
    assert_eq!(terms.is_term(symbol), Wordness::Term);
    assert_eq!(
        terms.symbol_meaning(symbol),
        SymbolMeaning::Word("enum-member".into())
    );
}

#[test]
fn a_parameter_word_reads_as_its_text() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = terms.term_symbol(ParameterKind::PositionalOrKeyword);
    assert_eq!(terms.is_term(symbol), Wordness::Term);
    assert_eq!(
        terms.symbol_meaning(symbol),
        SymbolMeaning::Word("positional-or-keyword".into())
    );
}

#[test]
fn a_value_word_reads_as_its_text() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = terms.term_symbol(ValueKind::SequenceOfMappings);
    assert_eq!(terms.is_term(symbol), Wordness::Term);
    assert_eq!(
        terms.symbol_meaning(symbol),
        SymbolMeaning::Word("sequence-of-mappings".into())
    );
}

#[test]
fn the_null_word_reads_as_its_text() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = terms.term_symbol(ValueKind::Null);
    assert_eq!(terms.is_term(symbol), Wordness::Term);
    assert_eq!(
        terms.symbol_meaning(symbol),
        SymbolMeaning::Word("null".into())
    );
}

#[test]
fn a_mapping_word_reads_as_its_text() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = terms.term_symbol(MappingKind::SequenceMember);
    assert_eq!(terms.is_term(symbol), Wordness::Term);
    assert_eq!(
        terms.symbol_meaning(symbol),
        SymbolMeaning::Word("sequence-member".into())
    );
}

#[test]
fn a_dependency_word_reads_as_its_text() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = terms.term_symbol(DependencyKind::Dev);
    assert_eq!(terms.is_term(symbol), Wordness::Term);
    assert_eq!(
        terms.symbol_meaning(symbol),
        SymbolMeaning::Word("dev".into())
    );
}

#[test]
fn a_name_a_file_wrote_is_no_word() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    assert_eq!(terms.symbol_meaning(7_u32.into()), SymbolMeaning::Name);
}

#[test]
fn a_number_past_the_last_word_is_no_word() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    assert_eq!(
        terms.symbol_meaning(0xffff_00ff_u32.into()),
        SymbolMeaning::Unassigned
    );
}

#[test]
fn symbol_meaning_names_every_corner() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    assert_eq!(terms.symbol_meaning(7_u32.into()), SymbolMeaning::Name);
    assert_eq!(
        terms.symbol_meaning(0xffff_0000_u32.into()),
        SymbolMeaning::Word("function".into())
    );
    assert_eq!(
        terms.symbol_meaning(0xffff_05ff_u32.into()),
        SymbolMeaning::Unknown(255_u8.into())
    );
    assert_eq!(
        terms.symbol_meaning(0xffff_0700_u32.into()),
        SymbolMeaning::Unassigned
    );
}

#[test]
fn every_reason_has_a_name_of_its_own() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let cases = [
        (AbsenceCause::NoSuchConstruct, "no-such-construct"),
        (AbsenceCause::NotCode, "not-code"),
        (AbsenceCause::NotAKeyedDocument, "not-a-keyed-document"),
        (AbsenceCause::NotADocument, "not-a-document"),
        (AbsenceCause::NotYetRead, "not-yet-read"),
        (AbsenceCause::NoManifests, "no-manifests"),
    ];
    for (cause, name) in cases {
        assert_eq!(<&str>::from(terms.reason_name(cause)), name);
    }
}

#[test]
fn declared_terms_and_reserved_reasons_retain_their_wire_spellings() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let symbol = Symbol::from(0xffff_0000_u32);
    assert_eq!(
        terms.declared_terms().next(),
        Some(DeclaredTerm {
            symbol,
            text: "function".into()
        })
    );
    let reason = UnknownName {
        reason: UnknownReason::declared::<3>(),
        text: ReasonName::literal("wildcard-import"),
    };
    assert_eq!(<&str>::from(reason.text), "wildcard-import");
    assert_eq!(u32::from(terms.unknown_symbol(reason.reason)), 0xffff_0503);
    assert_eq!(u32::from(Symbol::EMPTY_WORD), 0);
    assert_eq!(u32::from(Symbol::NO_SYMBOL), u32::MAX);
}

#[test]
fn recorded_and_unrecorded_vocabularies_agree_at_every_wire_ordinal() {
    let terms = crate::catalog::service_test::catalog(Off).terms();
    let kit = Recorder::default();
    let reader = crate::catalog::service_test::catalog(kit.clone()).terms();
    let input = include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture");
    let blocks = [
        WordBlock::Declaration,
        WordBlock::Parameter,
        WordBlock::Value,
        WordBlock::Mapping,
        WordBlock::Dependency,
        WordBlock::Origin,
    ];
    assert_eq!(input.lines().count(), blocks.len());
    let starts = [
        0xffff_0000_u32,
        0xffff_0100,
        0xffff_0200,
        0xffff_0300,
        0xffff_0400,
        0xffff_0600,
    ];
    for ((block, words), start) in blocks.into_iter().zip(input.lines()).zip(starts) {
        let expected = words
            .split_ascii_whitespace()
            .map(NameText::from)
            .collect::<Vec<_>>();
        assert_eq!(reader.words_of(block).0, expected);
        for (ordinal, word) in expected.into_iter().enumerate() {
            let symbol = (start + u32::try_from(ordinal).expect("finite vocabulary")).into();
            assert_eq!(terms.symbol_meaning(symbol), SymbolMeaning::Word(word));
            assert_eq!(reader.symbol_meaning(symbol), SymbolMeaning::Word(word));
        }
    }
    assert_eq!(
        reader.words_of(WordBlock::Unknown).0,
        Vec::<NameText<'static>>::new()
    );
    let snapshot = kit.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.terms.words"].calls, 6);
    for point in [
        "relations.words.declaration",
        "relations.words.parameter",
        "relations.words.value",
        "relations.words.mapping",
        "relations.words.dependency",
        "relations.words.origin",
    ] {
        assert_eq!(points[point].calls, 1);
    }
}

/// Verify both the measurement identity and the component that opened each span.
#[derive(Clone)]
struct AttributedWords {
    point: &'static str,
    member: &'static str,
    recorder: Recorder,
}

impl Instruments for AttributedWords {
    type Start = <Recorder as Instruments>::Start;

    #[track_caller]
    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        if name != "relations.terms.words" {
            assert_eq!(name, self.point);
            let caller = Path::new(Location::caller().file());
            assert!(
                caller.ends_with(Path::new(self.member).join("item.rs")),
                "{caller:?}"
            );
        }
        self.recorder.enter(point)
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.recorder.leave(start, counts);
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.recorder.outcome(point, outcome);
    }
}

#[test]
fn each_projection_records_its_own_member_and_point() {
    let expected = include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture");
    for ((block, member, point), words) in [
        (
            WordBlock::Declaration,
            "declaration_kind",
            "relations.words.declaration",
        ),
        (
            WordBlock::Parameter,
            "parameter_kind",
            "relations.words.parameter",
        ),
        (WordBlock::Value, "value_kind", "relations.words.value"),
        (
            WordBlock::Mapping,
            "mapping_kind",
            "relations.words.mapping",
        ),
        (
            WordBlock::Dependency,
            "dependency_kind",
            "relations.words.dependency",
        ),
        (
            WordBlock::Origin,
            "dependency_origin",
            "relations.words.origin",
        ),
    ]
    .into_iter()
    .zip(expected.lines())
    {
        let recorder = Recorder::default();
        let reader = crate::catalog::service_test::catalog(AttributedWords {
            point,
            member,
            recorder: recorder.clone(),
        })
        .terms();
        assert_eq!(
            reader.words_of(block).0,
            words
                .split_ascii_whitespace()
                .map(NameText::from)
                .collect::<Vec<_>>()
        );
        let snapshot = recorder.snapshot().expect("closed vocabulary spans");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(points.len(), 2);
        assert_eq!(points["relations.terms.words"].calls, 1);
        assert_eq!(points[point].calls, 1);
    }
}

#[test]
fn projected_words_preserve_the_owner_and_the_whole_block() {
    check(&super::factory::new(
        Off,
        vocabularies::declaration_kind::factory::new(Off),
        vocabularies::parameter_kind::factory::new(Off),
        vocabularies::value_kind::factory::new(Off),
        vocabularies::mapping_kind::factory::new(Off),
        vocabularies::dependency_kind::factory::new(Off),
        vocabularies::dependency_origin::factory::new(Off),
    ));
}
fn check(service: &impl TermsServicePort) {
    let symbol = Symbol::from(0xffff_0000_u32);
    let function = NameText::from("function");
    assert_eq!(service.term_symbol(DeclarationKind::Function), symbol);
    assert_eq!(
        service.symbol_meaning(symbol),
        SymbolMeaning::Word(function)
    );
    assert_eq!(service.is_term(symbol), Wordness::Term);
    assert_eq!(
        service.reason_name(AbsenceCause::NotCode),
        NameText::from("not-code")
    );
    let unknown = Symbol::from(0xffff_0503_u32);
    assert_eq!(service.unknown_symbol(UnknownReason::from(3)), unknown);
    let declared = include_str!("../../tests/fixtures/catalog/django/declared-terms.capture")
        .lines()
        .map(|entry| {
            let (wire, spelling) = entry.split_once('\t').expect("wire and spelling");
            DeclaredTerm {
                symbol: Symbol::from(wire.parse::<u32>().expect("decimal symbol")),
                text: NameText::from(spelling),
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(service.declared_terms().collect::<Vec<_>>(), declared);
    let input = include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture");
    let expected = input
        .lines()
        .next()
        .expect("declaration words")
        .split_ascii_whitespace()
        .map(NameText::from)
        .collect::<Vec<_>>();
    assert_eq!(service.words_of(WordBlock::Declaration).0, expected);
    assert_eq!(service.owner_of(WordBlock::Declaration), "defines".into());
}

#[test]
fn individual_symbol_reads_do_not_collect_or_measure_whole_vocabularies() {
    let kit = Recorder::default();
    let reader = crate::catalog::service_test::catalog(kit.clone()).terms();
    let function = TermsSymbol::from(0xffff_0000);
    assert_eq!(reader.is_term(function), Wordness::Term);
    assert_eq!(
        reader.symbol_meaning(function),
        SymbolMeaning::Word("function".into())
    );
    let first = reader.declared_terms().next().expect("declaration block");
    assert_eq!(first.symbol, function);
    assert_eq!(first.text, "function".into());
    assert_eq!(kit.snapshot().expect("no spans").threads.len(), 0);
}
