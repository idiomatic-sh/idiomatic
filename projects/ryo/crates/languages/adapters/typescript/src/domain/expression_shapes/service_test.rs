//! Unit cases for `ExpressionShapesService`.
use super::interface::ExpressionShapeRowsServicePort as _;
use super::interface::ExpressionShapesServicePort;
use super::types::ShapeWordsOutcome;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, ShapeTable, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::Branch;
use ryo_language::Count;
use ryo_language::ExpressionShapeRow;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use strum::EnumCount as _;

type Input = ();
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("leaf_node_produces_complete_shape_words"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(true),
}];

fn subject(service: &impl ExpressionShapesServicePort, (): ()) -> bool {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Identifier)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(1_u32));
    let table = TreeRead::finished(builder).as_ref();
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&b"x"[..]),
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
    let mut shapes = ShapeTable::default();
    let mut key_buf = ShapeKeyBuffer {
        index: &mut shapes.index,
        classes: &shapes.classes.0,
        completeness: KeyCompleteness::Whole,
    };
    service.words(&file, Position::from(0_u32), &mut sink, &mut key_buf)
        == ShapeWordsOutcome::Emitted
        && key_buf.completeness == KeyCompleteness::Whole
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let keys = ryo_language::author::concepts::keys::factory::new(QuietKit);
    let indexes = crate::domain::model::factory::new(QuietKit, keys.clone());
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        indexes.clone(),
        keys.clone(),
        ryo_language::author::concepts::key_classes::factory::new(QuietKit, keys.clone()),
    ));
    let service = super::factory::new(
        QuietKit,
        views,
        syntax,
        names,
        indexes,
        keys.clone(),
        ryo_language::author::concepts::key_classes::factory::new(QuietKit, keys),
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// A non-root identifier has one complete shape class.
fn check<Provider>(service: &Provider)
where
    Provider: ExpressionShapesServicePort,
{
    let mut sample = fixture::sample(b"x", &[Branch(Node::Identifier, 0, 1, &[])]);

    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["x"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    let mut shapes = ShapeTable::default();
    let mut key = ShapeKeyBuffer {
        index: &mut shapes.index,
        classes: &shapes.classes.0,
        completeness: KeyCompleteness::Whole,
    };
    assert_eq!(
        service.words(&input, 1_u32.into(), &mut sink, &mut key),
        ShapeWordsOutcome::Emitted
    );
    let mut expression_shape_out = fixture::rows([]);
    let expression_shape_expected = fixture::rows([ExpressionShapeRow {
        file: 0_u32.into(),
        id: 1_u64.into(),
        shape: 1_u64.into(),
        span: fixture::span(0, 1),
    }]);
    assert_ne!(expression_shape_out, expression_shape_expected);
    Provider::ExpressionShapeRows::from((service, &mut expression_shape_out))
        .expression_shape_rows(&input, &mut words);
    assert_eq!(expression_shape_out, expression_shape_expected);
}
