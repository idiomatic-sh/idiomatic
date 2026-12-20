//! Unit cases for `DecorationsService`.
use super::interface::DecoratesRowsServicePort as _;
use super::interface::DecorationsServicePort;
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
use ryo_language::Count;
use ryo_language::DecoratesRow;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use strum::EnumCount as _;

type Input = ();
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("non_call_decorator_has_empty_arguments"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(String::new()),
}];

fn subject(service: &impl DecorationsServicePort, (): ()) -> String {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Decorator)),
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
    let sym = service.arguments(&file, &mut sink, Position::from(0_u32));
    Option::<NameText<'_>>::from(syntax.text_of(&sink, sym))
        .map_or_else(String::new, |text| <&str>::from(text).to_owned())
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let assembly = crate::domain::word_assembly::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
    );
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        assembly.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names, assembly);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Extract the decorator name and the source between its parentheses.
fn check<Provider>(service: &Provider)
where
    Provider: DecorationsServicePort,
{
    let mut sample = fixture::sample(
        b"@f(x) class A{}",
        &[Branch(
            Node::ClassDeclaration,
            0,
            15,
            &[Branch(
                Node::Decorator,
                0,
                5,
                &[Branch(
                    Node::CallExpression,
                    1,
                    5,
                    &[
                        Branch(Node::Identifier, 1, 2, &[]),
                        Branch(Node::Identifier, 3, 4, &[]),
                    ],
                )],
            )],
        )],
    );

    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["f", "x"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(
        service.arguments(&input, &mut sink, 2_u32.into()),
        1_u32.into()
    );
    let mut decorates_out = fixture::rows([]);
    let decorates_expected = fixture::rows([DecoratesRow {
        file: 0_u32.into(),
        occurrence: 2_u64.into(),
        declaration: 1_u64.into(),
        ordinal: 0_i64.into(),
        target: 0_u32.into(),
        arguments: 1_u32.into(),
        span: fixture::span(0, 5),
    }]);
    assert_ne!(decorates_out, decorates_expected);
    Provider::DecoratesRows::from((service, &mut decorates_out)).decorates_rows(&input, &mut words);
    assert_eq!(decorates_out, decorates_expected);
}
