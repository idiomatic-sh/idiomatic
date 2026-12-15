//! Unit cases for `DecorationsService`.

use super::interface::DecorationsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::domain::tokens::types::Token;
use crate::fixtures::{contract::QuietKit, contracts as fixture};
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FrozenDictionary, Offset, Position, TreeWrite as _,
};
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
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = ryo_language::TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        kind_bits(Kind::Node(Node::Decorator)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(0_u32));
    let table = ryo_language::TreeRead::finished(builder).as_ref();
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
    let mut dict = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::factory::tree_readers(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
    );
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    let sym = service.arguments(&file, &mut sink, Position::from(0_u32));
    syntax
        .text_of(&sink, sym)
        .map_or_else(String::new, |text| <&str>::from(text).to_owned())
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let assembly = crate::domain::word_assembly::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        assembly.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names, assembly);
    run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Extract the decorator name and the source between its parentheses.
fn check(service: &impl DecorationsServicePort) {
    use crate::fixtures::contracts::{dictionary, rows, span};
    use fixture::Element::Branch;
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
    let mut words = dictionary(QuietKit, &["f", "x"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(
        service.arguments(&input, &mut sink, 2_u32.into()),
        1_u32.into()
    );
    let mut decorates_out = rows([]);
    let decorates_expected = rows([ryo_language::DecoratesRow {
        file: 0_u32.into(),
        occurrence: 2_u64.into(),
        declaration: 1_u64.into(),
        ordinal: 0_i64.into(),
        target: 0_u32.into(),
        arguments: 1_u32.into(),
        span: span(0, 5),
    }]);
    assert_ne!(decorates_out, decorates_expected);
    service.decorates_rows(&input, &mut words, &mut decorates_out);
    assert_eq!(decorates_out, decorates_expected);
}
