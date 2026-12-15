//! Terms regression cases.
use crate::{
    TermsService,
    terms::interface::{Terms as _, TermsServicePort},
    terms::types::{
        AbsenceCause, DeclarationKind, DependencyKind, MappingKind, ParameterKind, SymbolMeaning,
        ValueKind, Wordness,
    },
};

#[test]
fn a_declaration_word_reads_as_its_text() {
    let symbol = TermsService.term_symbol(DeclarationKind::EnumMember);
    assert_eq!(TermsService.is_term(symbol), Wordness::Term);
    assert_eq!(
        TermsService.symbol_meaning(symbol),
        SymbolMeaning::Word("enum-member".into())
    );
}

#[test]
fn a_parameter_word_reads_as_its_text() {
    let symbol = TermsService.term_symbol(ParameterKind::PositionalOrKeyword);
    assert_eq!(TermsService.is_term(symbol), Wordness::Term);
    assert_eq!(
        TermsService.symbol_meaning(symbol),
        SymbolMeaning::Word("positional-or-keyword".into())
    );
}

#[test]
fn a_value_word_reads_as_its_text() {
    let symbol = TermsService.term_symbol(ValueKind::SequenceOfMappings);
    assert_eq!(TermsService.is_term(symbol), Wordness::Term);
    assert_eq!(
        TermsService.symbol_meaning(symbol),
        SymbolMeaning::Word("sequence-of-mappings".into())
    );
}

#[test]
fn the_null_word_reads_as_its_text() {
    let symbol = TermsService.term_symbol(ValueKind::Null);
    assert_eq!(TermsService.is_term(symbol), Wordness::Term);
    assert_eq!(
        TermsService.symbol_meaning(symbol),
        SymbolMeaning::Word("null".into())
    );
}

#[test]
fn a_mapping_word_reads_as_its_text() {
    let symbol = TermsService.term_symbol(MappingKind::SequenceMember);
    assert_eq!(TermsService.is_term(symbol), Wordness::Term);
    assert_eq!(
        TermsService.symbol_meaning(symbol),
        SymbolMeaning::Word("sequence-member".into())
    );
}

#[test]
fn a_dependency_word_reads_as_its_text() {
    let symbol = TermsService.term_symbol(DependencyKind::Dev);
    assert_eq!(TermsService.is_term(symbol), Wordness::Term);
    assert_eq!(
        TermsService.symbol_meaning(symbol),
        SymbolMeaning::Word("dev".into())
    );
}

#[test]
fn a_name_a_file_wrote_is_no_word() {
    assert_eq!(
        TermsService.symbol_meaning(7_u32.into()),
        SymbolMeaning::Name
    );
}

#[test]
fn a_number_past_the_last_word_is_no_word() {
    assert_eq!(
        TermsService.symbol_meaning(0xffff_00ff_u32.into()),
        SymbolMeaning::Unassigned
    );
}

#[test]
fn symbol_meaning_names_every_corner() {
    assert_eq!(
        TermsService.symbol_meaning(7_u32.into()),
        SymbolMeaning::Name
    );
    assert_eq!(
        TermsService.symbol_meaning(0xffff_0000_u32.into()),
        SymbolMeaning::Word("function".into())
    );
    assert_eq!(
        TermsService.symbol_meaning(0xffff_05ff_u32.into()),
        SymbolMeaning::Unknown(255_u8.into())
    );
    assert_eq!(
        TermsService.symbol_meaning(0xffff_0700_u32.into()),
        SymbolMeaning::Unassigned
    );
}

#[test]
fn every_reason_has_a_name_of_its_own() {
    let cases = [
        (AbsenceCause::NoSuchConstruct, "no-such-construct"),
        (AbsenceCause::NotCode, "not-code"),
        (AbsenceCause::NotAKeyedDocument, "not-a-keyed-document"),
        (AbsenceCause::NotADocument, "not-a-document"),
        (AbsenceCause::NotYetRead, "not-yet-read"),
        (AbsenceCause::NoManifests, "no-manifests"),
    ];
    for (cause, name) in cases {
        assert_eq!(<&str>::from(TermsService.reason_name(cause)), name);
    }
}

#[test]
fn declared_terms_and_reserved_reasons_retain_their_wire_spellings() {
    use super::types::{ReasonName, Symbol, UnknownReason};
    use crate::terms::types::{DeclaredTerm, UnknownName};
    let symbol = Symbol::from(0xffff_0000_u32);
    assert_eq!(
        TermsService.declared_terms().next(),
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
    assert_eq!(
        u32::from(TermsService.unknown_symbol(reason.reason)),
        0xffff_0503
    );
    assert_eq!(u32::from(Symbol::EMPTY_WORD), 0);
    assert_eq!(u32::from(Symbol::NO_SYMBOL), u32::MAX);
}

#[test]
fn typing_and_stateless_vocabularies_agree_at_every_wire_ordinal() {
    use crate::terms::types::WordBlock;
    let kit = instrumentation::recording::Recorder::default();
    let reader = super::factory::new(kit.clone());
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
            .map(ryo_table::table::types::NameText::from)
            .collect::<Vec<_>>();
        assert_eq!(reader.words_of(block), expected);
        for (ordinal, word) in expected.into_iter().enumerate() {
            let symbol = (start + u32::try_from(ordinal).expect("finite vocabulary")).into();
            assert_eq!(
                TermsService.symbol_meaning(symbol),
                SymbolMeaning::Word(word)
            );
            assert_eq!(reader.symbol_meaning(symbol), SymbolMeaning::Word(word));
        }
    }
    assert_eq!(
        reader.words_of(WordBlock::Unknown),
        Vec::<ryo_table::table::types::NameText<'static>>::new()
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
    recorder: instrumentation::recording::Recorder,
}

impl instrumentation::Instruments for AttributedWords {
    type Start = <instrumentation::recording::Recorder as instrumentation::Instruments>::Start;

    #[track_caller]
    fn enter(&self, point: instrumentation::PointName) -> Self::Start {
        let name = <&str>::from(point);
        if name != "relations.terms.words" {
            assert_eq!(name, self.point);
            let caller = std::path::Path::new(std::panic::Location::caller().file());
            assert!(
                caller.ends_with(std::path::Path::new(self.member).join("item.rs")),
                "{caller:?}"
            );
        }
        self.recorder.enter(point)
    }

    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        self.recorder.leave(start, counts);
    }

    fn outcome(&self, point: instrumentation::PointName, outcome: instrumentation::OutcomeName) {
        self.recorder.outcome(point, outcome);
    }
}

#[test]
fn each_projection_records_its_own_member_and_point() {
    use crate::terms::types::WordBlock;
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
        let recorder = instrumentation::recording::Recorder::default();
        let reader = super::factory::new(AttributedWords {
            point,
            member,
            recorder: recorder.clone(),
        });
        assert_eq!(
            reader.words_of(block),
            words
                .split_ascii_whitespace()
                .map(ryo_table::table::types::NameText::from)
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
    check(&super::factory::new(instrumentation::Off));
}
fn check(service: &impl TermsServicePort) {
    use crate::terms::types::WordBlock;
    let input = include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture");
    let expected = input
        .lines()
        .next()
        .expect("declaration words")
        .split_ascii_whitespace()
        .map(ryo_table::table::types::NameText::from)
        .collect::<Vec<_>>();
    assert_eq!(service.words_of(WordBlock::Declaration), expected);
    assert_eq!(service.owner_of(WordBlock::Declaration), "defines".into());
}

#[test]
fn individual_symbol_reads_do_not_collect_or_measure_whole_vocabularies() {
    let kit = instrumentation::recording::Recorder::default();
    let reader = super::factory::new(kit.clone());
    let function = crate::terms::types::Symbol::from(0xffff_0000);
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
