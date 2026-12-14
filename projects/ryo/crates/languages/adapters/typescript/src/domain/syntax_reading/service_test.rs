//! Unit cases for `SyntaxReadingService` and `WordSink`.

use super::interface::SyntaxReading as _;
use super::service::SyntaxReadingService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, Flag, FrozenDictionary, Intern as _, NameText, Offset,
    Position, Symbol, TextBytes, TreeWrite as _, finished, writer,
};
use strum::EnumCount as _;

/// Scenarios testing composite name assembly and lookup in `WordSink`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Building a composite name from text and span parts returns the joined string and truncates the buffer.
    CompositeName,
}

type Input = Scenario;
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("composite_name_assembles_and_truncates_buffer"),
    word: Word::Succeeds,
    input: || Scenario::CompositeName,
    expect: Expect::Value(String::new()),
}];

fn subject(scenario: Scenario) -> String {
    match scenario {
        Scenario::CompositeName => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let mut buf = WordBuffer::default();
            let mut sink = SyntaxReadingService.word_sink(&mut words, &mut buf);
            let src = ByteSlice::from(&b"alpha.beta"[..]);
            let mark = SyntaxReadingService.begin_name(&mut sink);
            SyntaxReadingService.push_text(&mut sink, NameText::from("pre:"));
            SyntaxReadingService.push_span(
                &mut sink,
                src,
                Offset::from(0_u32),
                Offset::from(5_u32),
            );
            let sym = SyntaxReadingService.end_name(&mut sink, mark);
            let got = SyntaxReadingService.text_of(&sink, sym).map(<&str>::from);
            assert_eq!(got, Some("pre:alpha"), "composite name must match");
            assert!(sink.built.0.is_empty(), "end_name must truncate buffer");
            String::new()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    check_call_specifiers(b"require('dep','other')", 7, Flag::Raised);
    check_call_specifiers(b"resolve('dep','other')", 7, Flag::Lowered);
    check_call_specifiers(br"\u0072equire('dep','other')", 12, Flag::Lowered);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let bad = Symbol::from(u32::from(
        words.intern(TextBytes::from(b"part\xff".as_slice())),
    ));
    let mut buf = WordBuffer::default();
    let mut sink = SyntaxReadingService.word_sink(&mut words, &mut buf);
    let empty = SyntaxReadingService.derived(&mut sink, NameText::from(""));
    assert_eq!(
        SyntaxReadingService.text_of(&sink, empty),
        Some(NameText::from(""))
    );
    assert_eq!(SyntaxReadingService.text_of(&sink, bad), None);
    SyntaxReadingService.push_text(&mut sink, NameText::from("known"));
    SyntaxReadingService.push_name(&mut sink, bad);
    assert_eq!(sink.built.0, "known");
}

/// Only the first argument of a call spelled `require` is a module specifier.
fn check_call_specifiers(source: &[u8], end_of_name: u32, expected: Flag) {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut builder = writer(&mut tree, count);
    let field = FieldCode::from(0_u16);
    builder.enter_node(
        kind_bits(Kind::Node(Node::CallExpression)),
        field,
        Offset::from(0_u32),
    );
    for (kind, start, end) in [
        (Node::Identifier, 0_u32, end_of_name),
        (Node::Literal, end_of_name + 1, end_of_name + 6),
        (Node::Literal, end_of_name + 7, end_of_name + 14),
    ] {
        builder.enter_node(kind_bits(Kind::Node(kind)), field, Offset::from(start));
        builder.leave_node(Offset::from(end));
    }
    builder.leave_node(Offset::from(end_of_name + 15));
    let file = TypeScriptFile {
        table: finished(&mut builder),
        source: ByteSlice::from(source),
        file: FileId::from(0_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &TokenSpellings::default(),
    };
    let first = Position::from(2_u32);
    let second = Position::from(3_u32);
    assert_eq!(SyntaxReadingService.specifier(&file, first), expected);
    assert_eq!(SyntaxReadingService.specifier(&file, second), Flag::Lowered);
}
