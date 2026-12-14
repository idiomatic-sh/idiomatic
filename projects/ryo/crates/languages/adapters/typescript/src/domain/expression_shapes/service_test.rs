//! Unit cases for `ExpressionShapesService`.

use super::interface::ExpressionShapesServicePort;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, ShapeTable, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::domain::tokens::types::Token;
use crate::fixtures::{contract::QuietKit, contracts as fixture};
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FrozenDictionary, Offset, Position, TreeWrite as _,
    finished, writer,
};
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
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut builder = writer(&mut tree, kind_count);
    builder.enter_node(
        kind_bits(Kind::Node(Node::Identifier)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(1_u32));
    let table = finished(&mut builder);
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
    let mut dict = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::factory::tree_readers(QuietKit);
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    let mut shapes = ShapeTable::default();
    let mut key_buf = ShapeKeyBuffer {
        index: &mut shapes.index,
        classes: &shapes.classes,
        completeness: KeyCompleteness::Whole,
    };
    service
        .words(&file, Position::from(0_u32), &mut sink, &mut key_buf)
        .is_some()
        && key_buf.completeness == KeyCompleteness::Whole
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        crate::domain::model::factory::new(QuietKit, ryo_language::KeysService),
        ryo_language::KeysService,
    ));
    let service = super::factory::new(
        QuietKit,
        views,
        syntax,
        names,
        crate::domain::model::factory::new(QuietKit, ryo_language::KeysService),
        ryo_language::KeysService,
    );
    run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// A non-root identifier has one complete shape class.
fn check(service: &impl ExpressionShapesServicePort) {
    use crate::fixtures::contracts::{dictionary, rows, span};
    use fixture::Element::Branch;
    let mut sample = fixture::sample(b"x", &[Branch(Node::Identifier, 0, 1, &[])]);

    let input = sample.file();
    let mut words = dictionary(QuietKit, &["x"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    let mut shapes = ShapeTable::default();
    let mut key = ShapeKeyBuffer {
        index: &mut shapes.index,
        classes: &shapes.classes,
        completeness: KeyCompleteness::Whole,
    };
    assert_eq!(
        service.words(&input, 1_u32.into(), &mut sink, &mut key),
        Some(())
    );
    let mut expression_shape_out = rows([]);
    let expression_shape_expected = rows([ryo_language::ExpressionShapeRow {
        file: 0_u32.into(),
        id: 1_u64.into(),
        shape: 1_u64.into(),
        span: span(0, 1),
    }]);
    assert_ne!(expression_shape_out, expression_shape_expected);
    service.expression_shape_rows(&input, &mut words, &mut expression_shape_out);
    assert_eq!(expression_shape_out, expression_shape_expected);
}
