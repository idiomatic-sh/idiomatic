//! Unit cases for `CallArgumentReaderService`.
use super::interface::CallArgumentReaderServicePort;
use super::interface::CallArgumentRowsServicePort as _;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::Branch;
use ryo_language::CallArgumentRow;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use strum::EnumCount as _;

type Input = ();
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("non_call_node_has_no_arguments_and_non_identifier_passes_none"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(0_usize),
}];

fn subject(service: &impl CallArgumentReaderServicePort, (): ()) -> usize {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Program)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(0_u32));
    let table = TreeRead::finished(builder).as_ref();
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&[][..]),
        file: FileId::from(0_u32),
        model: &mut model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &decoded,
    };
    let mut dict = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    assert_eq!(
        service.passed(&file, &mut sink, Position::from(0_u32)),
        Symbol::NO_SYMBOL
    );
    service.arguments_of(&file, Position::from(0_u32)).count()
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Keep source argument order and resolve a plain identifier.
fn check<Provider>(service: &Provider)
where
    Provider: CallArgumentReaderServicePort,
{
    let mut sample = fixture::sample(
        b"f(x)",
        &[Branch(
            Node::CallExpression,
            0,
            4,
            &[
                Branch(Node::Identifier, 0, 1, &[]),
                Branch(Node::Identifier, 2, 3, &[]),
            ],
        )],
    );

    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["x"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(
        service
            .arguments_of(&input, 1_u32.into())
            .collect::<Vec<_>>(),
        [Position::from(3_u32)]
    );
    assert_eq!(
        service.passed(&input, &mut sink, 3_u32.into()),
        0_u32.into()
    );
    let mut call_argument_out = fixture::rows([]);
    let call_argument_expected = fixture::rows([CallArgumentRow {
        file: 0_u32.into(),
        call: 1_u64.into(),
        position: 0_i64.into(),
        expression: 3_u64.into(),
        passes: 0_u32.into(),
        span: fixture::span(2, 3),
    }]);
    assert_ne!(call_argument_out, call_argument_expected);
    Provider::CallArgumentRows::from((service, &mut call_argument_out))
        .call_argument_rows(&input, &mut words);
    assert_eq!(call_argument_out, call_argument_expected);
}
