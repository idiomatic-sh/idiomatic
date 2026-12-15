//! Unit cases for `CallArgumentReaderService`.

use super::interface::CallArgumentReaderServicePort;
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
    ByteSlice, Count, FieldCode, FileId, FrozenDictionary, NO_SYMBOL, Offset, Position,
    TreeWrite as _,
};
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
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = ryo_language::TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        kind_bits(Kind::Node(Node::Program)),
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
    assert_eq!(
        service.passed(&file, &mut sink, Position::from(0_u32)),
        NO_SYMBOL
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
    run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Keep source argument order and resolve a plain identifier.
fn check(service: &impl CallArgumentReaderServicePort) {
    use crate::fixtures::contracts::{dictionary, rows, span};
    use fixture::Element::Branch;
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
    let mut words = dictionary(QuietKit, &["x"]);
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
    let mut call_argument_out = rows([]);
    let call_argument_expected = rows([ryo_language::CallArgumentRow {
        file: 0_u32.into(),
        call: 1_u64.into(),
        position: 0_i64.into(),
        expression: 3_u64.into(),
        passes: 0_u32.into(),
        span: span(2, 3),
    }]);
    assert_ne!(call_argument_out, call_argument_expected);
    service.call_argument_rows(&input, &mut words, &mut call_argument_out);
    assert_eq!(call_argument_out, call_argument_expected);
}
