//! Unit cases for `FileViewService`.

use super::interface::FileViewServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects::Written;
use ryo_language::{ByteSpan, Dictionaries as _, FileTrees as _, NodeId};
use ryo_language::{FrozenDictionary, NameText};

/// Scenarios exercising `FileViewService::word`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Interning the same word twice returns the same symbol.
    IdempotentIntern,
}

type Input = Scenario;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("interning_same_text_returns_identical_symbol"),
    word: Word::Succeeds,
    input: || Scenario::IdempotentIntern,
    expect: Expect::Value(true),
}];

fn subject(scenario: Scenario) -> bool {
    let service = super::factory::new(QuietKit);
    match scenario {
        Scenario::IdempotentIntern => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            let first = service.word(&mut words, NameText::from("alpha"));
            let second = service.word(&mut words, NameText::from("alpha"));
            let third = service.word(&mut words, NameText::from("beta"));
            first == second && first != third
        }
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit), QuietKit);
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::file_view::service::DiagnosticWriter.syntax_error_rows"
    ));
    point
        .verify_once(|| check(&super::factory::new(point.worker()), point.storage()))
        .expect("one projection recorded by the worker");
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A recovered parse still exposes all spans and preserves the recorded diagnostic.
fn check<I>(service: &impl FileViewServicePort<Instruments = I>, storage: I)
where
    I: ryo_language::Instruments,
{
    use super::types::{TokenSpellings, TypeScriptFile};
    use crate::domain::model::types::ReadIndexes;
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::{service::kind_bits, types::Kind};
    use crate::domain::tokens::types::Token;
    use ryo_language::{Count, FileId, Intern as _, Position, Symbol, TextBytes, TreeWrite as _};
    use strum::EnumCount as _;
    let mut table = ryo_language::FileTreeFactory::new(storage.clone()).empty();
    let mut builder = ryo_language::writer(&mut table, Count::from(Node::COUNT + Token::COUNT));
    let kind = Kind::Node(Node::Identifier);
    let start = 1_u32.into();
    let end = 2_u32.into();
    let span = ByteSpan { start, end };
    builder.enter_node(kind_bits(Kind::Node(Node::Program)), 0.into(), 0_u32.into());
    builder.enter_node(kind_bits(kind), 0.into(), start);
    builder.diagnose(start, end, NameText::from("unexpected x"));
    builder.leave_node(end);
    builder.leave_node(end);
    let opened = service.open(&mut builder);
    assert_eq!(opened.elements, Count::from(2_usize));
    let file = TypeScriptFile {
        table: opened.table,
        source: b" x".as_slice().into(),
        file: FileId::from(7_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &TokenSpellings::default(),
    };
    let at = Position::from(1_u32);
    assert_eq!(
        service
            .of_kinds(&file, &[kind, Kind::Node(Node::Program)])
            .collect::<Vec<_>>(),
        [at, Position::from(0_u32)]
    );
    assert_eq!(service.written(&file, at), NameText::from("x"));
    assert_eq!(service.span_at(&file, at), span);
    assert_eq!(
        service.node_cell(&file, at),
        NodeId::from(0x0007_0000_0001_u64)
    );
    let mut words =
        ryo_language::DictionaryFactory::new(storage).layer(&FrozenDictionary::default());
    let [message, phase, impact, code] = ["unexpected x", "parse", "incomplete", "unspecified"]
        .map(|text| Symbol::from(u32::from(words.intern(TextBytes::from(text.as_bytes())))));
    assert_eq!(service.word(&mut words, NameText::from("parse")), phase);
    let mut out = Written {
        rows: Vec::new(),
        partial: 0,
        reports: Vec::new(),
    };
    let expected = Written {
        rows: vec![ryo_language::SyntaxErrorRow {
            id: NodeId::from(0x0007_8000_0000_u64),
            file: FileId::from(7_u32),
            span,
            message,
            phase,
            impact,
            code,
        }],
        partial: 0,
        reports: Vec::new(),
    };
    assert_ne!(out, expected);
    service.syntax_error_rows(&file, &mut words, &mut out);
    assert_eq!(out, expected);
}
