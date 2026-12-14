//! Unit cases for `ExpressionShapesService`.

use super::interface::ExpressionShapesServicePort as _;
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

fn subject((): ()) -> bool {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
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
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let mut sink = crate::factory::tree_readers(crate::fixtures::contract::QuietKit)
        .1
        .word_sink(&mut dict, &mut buf);
    let mut shapes = ShapeTable::default();
    let mut key_buf = ShapeKeyBuffer {
        index: &mut shapes.index,
        classes: &shapes.classes,
        completeness: KeyCompleteness::Whole,
    };
    reader()
        .words(&file, Position::from(0_u32), &mut sink, &mut key_buf)
        .is_some()
        && key_buf.completeness == KeyCompleteness::Whole
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::ExpressionShapesServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    let names = crate::domain::name_facts::factory::new(instruments, views.clone(), syntax.clone());
    super::factory::new(instruments, views, syntax, names)
}
