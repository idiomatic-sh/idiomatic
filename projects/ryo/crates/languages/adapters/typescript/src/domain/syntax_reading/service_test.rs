//! Unit cases for `crate::factory::tree_readers(QuietKit).1` and `WordSink`.

use super::interface::SyntaxReadingServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects::Written;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, Flag, FrozenDictionary, Intern as _, NameText, Offset,
    Position, Symbol, TextBytes, TreeWrite as _, finished, writer,
};
use ryo_language::{ByteSpan, Dictionaries as _, FileTrees as _, NodeId};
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
    let service = super::factory::new(QuietKit, crate::domain::file_view::factory::new(QuietKit));
    match scenario {
        Scenario::CompositeName => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            let mut buf = WordBuffer::default();
            let mut sink = service.word_sink(&mut words, &mut buf);
            let src = ByteSlice::from(&b"alpha.beta"[..]);
            let mark = service.begin_name(&mut sink);
            service.push_text(&mut sink, NameText::from("pre:"));
            service.push_span(&mut sink, src, Offset::from(0_u32), Offset::from(5_u32));
            let sym = service.end_name(&mut sink, mark);
            let got = service.text_of(&sink, sym).map(<&str>::from);
            assert_eq!(got, Some("pre:alpha"), "composite name must match");
            assert!(sink.built.0.is_empty(), "end_name must truncate buffer");
            String::new()
        }
    }
}

#[test]
fn succeeds() {
    check(
        &super::factory::new(QuietKit, crate::domain::file_view::factory::new(QuietKit)),
        QuietKit,
    );
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::syntax_reading::service::NumericWriter.numeric_literal_rows"
    ));
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    crate::domain::file_view::factory::new(point.worker()),
                ),
                point.storage(),
            );
        })
        .expect("one projection recorded by the worker");
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    check_call_specifiers(b"require('dep','other')", 7, Flag::Raised);
    check_call_specifiers(b"resolve('dep','other')", 7, Flag::Lowered);
    check_call_specifiers(br"\u0072equire('dep','other')", 12, Flag::Lowered);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let service = super::factory::new(QuietKit, crate::domain::file_view::factory::new(QuietKit));
    let bad = Symbol::from(u32::from(
        words.intern(TextBytes::from(b"part\xff".as_slice())),
    ));
    let mut buf = WordBuffer::default();
    let mut sink = service.word_sink(&mut words, &mut buf);
    let empty = service.derived(&mut sink, NameText::from(""));
    assert_eq!(service.text_of(&sink, empty), Some(NameText::from("")));
    assert_eq!(service.text_of(&sink, bad), None);
    service.push_text(&mut sink, NameText::from("known"));
    service.push_name(&mut sink, bad);
    assert_eq!(sink.built.0, "known");
}

/// Only the first argument of a call spelled `require` is a module specifier.
fn check_call_specifiers(source: &[u8], end_of_name: u32, expected: Flag) {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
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
    let service = super::factory::new(QuietKit, crate::domain::file_view::factory::new(QuietKit));
    let first = Position::from(2_u32);
    let second = Position::from(3_u32);
    assert_eq!(service.specifier(&file, first), expected);
    assert_eq!(service.specifier(&file, second), Flag::Lowered);
}

/// Record the numeric value separately from the token's source spelling.
fn literal<I>(table: &mut ryo_language::FileTree<I>) -> ryo_language::FileTreeWriter<'_, I>
where
    I: ryo_language::Instruments,
{
    use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
    let mut builder = writer(
        table,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    let kind = Kind::Node(Node::Literal);
    let start = 0_u32.into();
    let end = 3_u32.into();
    builder.enter_node(kind_bits(kind), 0.into(), start);
    builder.node_property(NUMERIC_KIND, "float".into());
    builder.node_property(NUMERIC_VALUE, "10".into());
    builder.token(kind_bits(Kind::Token(Token::Numeric)), 0.into(), start, end);
    builder.leave_node(end);
    builder
}

/// A single literal with distinct source spelling and decoded numeric value.
fn check<I>(service: &impl SyntaxReadingServicePort, storage: I)
where
    I: ryo_language::Instruments,
{
    use super::types::NameMark;
    use crate::domain::syntax::{constants::NUMERIC_VALUE, types::Leaf};
    use ryo_language::ParameterKind;
    let mut table = ryo_language::FileTreeFactory::new(storage.clone()).empty();
    let mut builder = literal(&mut table);
    let kind = Kind::Node(Node::Literal);
    let start = 0_u32.into();
    let end = 3_u32.into();
    let file = TypeScriptFile {
        table: finished(&mut builder),
        source: b"1_0".as_slice().into(),
        file: FileId::from(3_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &TokenSpellings::default(),
    };
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    assert_eq!(service.kind_bits(&file, root), kind_bits(kind));
    assert_eq!(service.kind(&file, root), kind);
    assert_eq!(service.is_token(&file, token), Leaf::Token);
    assert_eq!(service.parent(&file, token), root);
    assert_eq!(service.children(&file, root).collect::<Vec<_>>(), [token]);
    assert_eq!(
        service.nodes(&file, root).collect::<Vec<_>>(),
        Vec::<Position>::new()
    );
    assert_eq!(service.specifier(&file, root), Flag::Lowered);
    assert_eq!(service.start_of(&file, root), start);
    assert_eq!(service.end_of(&file, root), end);
    assert_eq!(service.decoded_of(&file, token), None);
    assert_eq!(
        service.property_of(&file, root, NUMERIC_VALUE),
        Some(NameText::from("10"))
    );
    assert_eq!(service.last(&file, root), root);
    assert_eq!(service.positions(&file).collect::<Vec<_>>(), [root, token]);
    assert_eq!(service.written(&file, root), NameText::from("1_0"));
    assert_eq!(
        service.parameter_kind(&file, root),
        ParameterKind::Positional
    );
    let mut words =
        ryo_language::DictionaryFactory::new(storage).layer(&FrozenDictionary::default());
    let [float, ten, raw, literal, joined] = ["float", "10", "1_0", "literal", "n=1_010"]
        .map(|text| Symbol::from(u32::from(words.intern(TextBytes::from(text.as_bytes())))));
    let mut buf = WordBuffer::default();
    buf.0.push_str("stale");
    let mut sink = service.word_sink(&mut words, &mut buf);

    assert_eq!(service.spelling(&file, &mut sink, root), raw);
    assert_eq!(service.kind_symbol(&file, &mut sink, root), literal);
    assert_eq!(service.derived(&mut sink, NameText::from("10")), ten);
    assert_eq!(service.text_of(&sink, ten), Some(NameText::from("10")));
    assert_eq!(service.begin_name(&mut sink), NameMark(0));
    service.push_text(&mut sink, NameText::from("n="));
    service.push_span(&mut sink, file.source, start, end);
    service.push_name(&mut sink, ten);
    assert_eq!(service.end_name(&mut sink, NameMark(0)), joined);
    let mut out = Written {
        rows: Vec::new(),
        partial: 0,
        reports: Vec::new(),
    };
    let expected = Written {
        rows: vec![ryo_language::NumericLiteralRow {
            id: NodeId::from(0x0003_0000_0000_u64),
            file: FileId::from(3_u32),
            span: ByteSpan { start, end },
            kind: float,
            value: ten,
            exact_digits: Flag::Raised,
        }],
        partial: 0,
        reports: Vec::new(),
    };
    assert_ne!(out, expected);
    service.numeric_literal_rows(&file, &mut words, &mut out);
    assert_eq!(out, expected);
}
