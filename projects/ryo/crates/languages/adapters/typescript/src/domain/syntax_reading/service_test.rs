//! Unit cases for `contracts::tree_readers(QuietKit).1` and `WordSink`.
use super::interface::NumericLiteralRowsServicePort as _;
use super::interface::SyntaxReadingServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Leaf, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{self, Element, Written};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::ParameterKind;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;

use ryo_replay::PointProbe;
use strum::EnumCount as _;

/// A two-argument call and the end of its callee.
struct Call {
    /// Source used for matching the callee as spelled.
    source: &'static [u8],
    /// Byte offset of the opening parenthesis.
    end_of_name: u32,
}

type Input = Call;
type Value = Flag;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("require_reads_the_first_argument_as_a_module_specifier"),
        word: Word::Succeeds,
        input: || Call {
            source: b"require('dep','other')",
            end_of_name: 7,
        },
        expect: Expect::Value(Flag::Raised),
    },
    Case {
        name: CaseName("resolve_does_not_mark_module_specifiers"),
        word: Word::Succeeds,
        input: || Call {
            source: b"resolve('dep','other')",
            end_of_name: 7,
        },
        expect: Expect::Value(Flag::Lowered),
    },
    Case {
        name: CaseName("escaped_callee_is_not_spelled_require"),
        word: Word::Succeeds,
        input: || Call {
            source: br"\u0072equire('dep','other')",
            end_of_name: 12,
        },
        expect: Expect::Value(Flag::Lowered),
    },
];

#[test]
fn succeeds() {
    optional_binding_decodes_only_the_identifier();

    check(
        &super::factory::new(
            QuietKit,
            ryo_language::author::concepts::decoded::factory::new(QuietKit),
            ryo_provider_fixtures::dictionaries(QuietKit),
            FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            crate::domain::file_view::factory::new(
                QuietKit,
                ryo_provider_fixtures::dictionaries(QuietKit),
                ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    ryo_provider_fixtures::dictionaries(QuietKit),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                ryo_provider_fixtures::cells(QuietKit),
            ),
        ),
        QuietKit,
    );
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::syntax_reading::service::NumericWriter.numeric_literal_rows"
    ));
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    ryo_language::author::concepts::decoded::factory::new(point.worker()),
                    ryo_provider_fixtures::dictionaries(point.worker()),
                    FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker())).clone(),
                    crate::domain::file_view::factory::new(
                        point.worker(),
                        ryo_provider_fixtures::dictionaries(point.worker()),
                        ryo_language::author::concepts::diagnostics::factory::new(
                            point.worker(),
                            ryo_provider_fixtures::dictionaries(point.worker()),
                            ryo_provider_fixtures::cells(point.worker()),
                        ),
                        ryo_provider_fixtures::cells(point.worker()),
                    ),
                ),
                point.storage(),
            );
        })
        .expect("one projection recorded by the worker");
    let service = super::factory::new(
        QuietKit,
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::diagnostics::factory::new(
                QuietKit,
                ryo_provider_fixtures::dictionaries(QuietKit),
                ryo_provider_fixtures::cells(QuietKit),
            ),
            ryo_provider_fixtures::cells(QuietKit),
        ),
    );
    plain_integer_float_is_exact(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let bad = Symbol::from(u32::from(Dictionaries::intern(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &mut words,
        TextBytes::from(b"part\xff".as_slice()),
    )));
    let mut buf = WordBuffer::default();
    let mut sink = service.word_sink(&mut words, &mut buf);
    let empty = service.derived(&mut sink, NameText::from(""));
    assert_eq!(
        service.text_of(&sink, empty),
        super::types::InternedText::Valid(NameText::from(""))
    );
    assert_eq!(
        service.text_of(&sink, bad),
        super::types::InternedText::InvalidUtf8
    );
}

/// Only the first argument of a call spelled `require` is a module specifier.
fn subject(
    service: &impl SyntaxReadingServicePort,
    Input {
        source,
        end_of_name,
    }: Input,
) -> Value {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, count);
    let field = FieldCode::from(0_u16);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::CallExpression)),
        field,
        Offset::from(0_u32),
    );
    for (kind, start, end) in [
        (Node::Identifier, 0_u32, end_of_name),
        (Node::Literal, end_of_name + 1, end_of_name + 6),
        (Node::Literal, end_of_name + 7, end_of_name + 14),
    ] {
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(kind)),
            field,
            Offset::from(start),
        );
        builder.leave_node(Offset::from(end));
    }
    builder.leave_node(Offset::from(end_of_name + 15));
    let file = TypeScriptFile {
        table: TreeRead::finished(builder).as_ref(),
        source: ByteSlice::from(source),
        file: FileId::from(0_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
    };
    let first = Position::from(2_u32);
    let second = Position::from(3_u32);
    assert_eq!(service.specifier(&file, second), Flag::Lowered);
    service.specifier(&file, first)
}

/// Record the numeric value separately from the token's source spelling.
fn literal<'a, T>(table: &'a mut T, value: NameText<'static>, end: Offset) -> &'a mut T
where
    T: TreeRead,
{
    let builder = TreeRead::writer(
        table,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    let literal_kind = Kind::Node(Node::Literal);
    let start = 0_u32.into();
    builder.enter_node(syntax_types::kind_bits(literal_kind), 0.into(), start);
    builder.node_property(NUMERIC_KIND, "float".into());
    builder.node_property(NUMERIC_VALUE, value);
    builder.token(
        syntax_types::kind_bits(Kind::Token(Token::Numeric)),
        0.into(),
        start,
        end,
    );
    builder.leave_node(end);
    builder
}

/// A single literal with distinct source spelling and decoded numeric value.
fn check<I, Provider>(service: &Provider, storage: I)
where
    I: Instruments,
    Provider: SyntaxReadingServicePort,
{
    let mut table = ryo_provider_fixtures::trees(storage.clone()).empty();
    let builder = literal(&mut table, "10".into(), 3_u32.into());
    let literal_kind = Kind::Node(Node::Literal);
    let start = 0_u32.into();
    let end = 3_u32.into();
    let input = TypeScriptFile {
        table: TreeRead::finished(builder).as_ref(),
        source: b"1_0".as_slice().into(),
        file: FileId::from(3_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
    };
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    let literal_bits = syntax_types::kind_bits(literal_kind);
    assert_eq!(service.kind_bits(&input, root), literal_bits);
    assert_eq!(service.kind(&input, root), literal_kind);
    assert_eq!(service.is_token(&input, token), Leaf::Token);
    assert_eq!(service.parent(&input, token), root);
    assert_eq!(service.children(&input, root).collect::<Vec<_>>(), [token]);
    assert_eq!(
        service.nodes(&input, root).collect::<Vec<_>>(),
        Vec::<Position>::new()
    );
    assert_eq!(service.specifier(&input, root), Flag::Lowered);
    assert_eq!(service.start_of(&input, root), start);
    assert_eq!(service.end_of(&input, root), end);
    assert_eq!(
        service.decoded_of(&input, token),
        super::types::TypeScriptDecodedText::Absent
    );
    assert_eq!(
        service.property_of(&input, root, NUMERIC_VALUE),
        super::types::ElementProperty::Recorded(NameText::from("10"))
    );
    assert_eq!(service.last(&input, root), root);
    assert_eq!(service.positions(&input).collect::<Vec<_>>(), [root, token]);
    assert_eq!(service.written(&input, root), NameText::from("1_0"));
    assert_eq!(
        service.parameter_kind(&input, root),
        ParameterKind::Positional
    );
    let mut words = contracts::dictionary(storage, &["float", "10", "1_0", "literal"]);
    let mut buf = WordBuffer::default();
    buf.0.push_str("stale");
    assert_eq!(
        service.word_sink(&mut words, &mut buf).built,
        &WordBuffer::default()
    );
    let mut sink = service.word_sink(&mut words, &mut buf);
    assert_eq!(
        service.spelling(&input, &mut sink, root),
        Symbol::from(2_u32)
    );
    assert_eq!(
        service.kind_symbol(&input, &mut sink, root),
        Symbol::from(3_u32)
    );
    assert_eq!(
        service.derived(&mut sink, NameText::from("10")),
        Symbol::from(1_u32)
    );
    assert_eq!(
        service.text_of(&sink, Symbol::from(1_u32)),
        super::types::InternedText::Valid(NameText::from("10"))
    );
    let mut out = Written {
        rows: Vec::new(),
        partial: 0,
        reports: Vec::new(),
    };
    let expected = Written {
        rows: vec![ryo_language::NumericLiteralRow {
            id: NodeId::from(0x0003_0000_0000_u64),
            file: FileId::from(3_u32),
            span: contracts::span(0, 3),
            kind: Symbol::from(0_u32),
            value: Symbol::from(1_u32),
            exact_digits: Flag::Raised,
        }],
        partial: 0,
        reports: Vec::new(),
    };
    assert_ne!(out, expected);
    Provider::NumericLiteralRows::from((service, &mut out))
        .numeric_literal_rows(&input, &mut words);
    assert_eq!(out, expected);
}

/// Read the exact decimal spelling through the same numeric relation as the worker.
fn plain_integer_float_is_exact<Provider>(service: &Provider)
where
    Provider: SyntaxReadingServicePort,
{
    let mut table = ryo_provider_fixtures::trees(QuietKit).empty();
    let builder = literal(&mut table, "1".into(), 1_u32.into());
    let input = TypeScriptFile {
        table: TreeRead::finished(builder).as_ref(),
        source: b"1".as_slice().into(),
        file: FileId::from(0_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
    };
    let mut words = contracts::dictionary(QuietKit, &[]);
    let mut out = contracts::rows([]);
    Provider::NumericLiteralRows::from((service, &mut out))
        .numeric_literal_rows(&input, &mut words);
    assert_eq!(out.rows.len(), 1);
    let literal = out.rows.first().expect("one number");
    assert_eq!(literal.exact_digits, Flag::Raised);
    assert_eq!(out.partial, 0);
}

fn optional_binding_decodes_only_the_identifier() {
    let syntax = contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    )
    .1;
    let mut sample = contracts::sample(
        br"\u0061?",
        &[Element::Branch(
            Node::Identifier,
            0,
            7,
            &[
                Element::Decoded(Token::Identifier, 0, 6, "a"),
                Element::Leaf(Token::Punctuator, 6, 7),
            ],
        )],
    );
    let file = sample.file();
    assert_eq!(syntax.written(&file, 2.into()), NameText::from(r"\u0061"));
    assert_eq!(
        syntax.decoded_of(&file, 2.into()),
        super::types::TypeScriptDecodedText::Decoded("a".into())
    );
    assert_eq!(
        syntax.decoded_of(&file, 3.into()),
        super::types::TypeScriptDecodedText::Absent
    );
}
