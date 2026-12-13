//! Unit cases for `ImportsService`.

use super::interface::Imports as _;
use super::service::ImportsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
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
    name: CaseName("non_import_node_has_no_import_source"),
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
        kind_bits(Kind::Node(Node::Program)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(0_u32));
    let table = finished(&mut builder);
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
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let mut sink = SyntaxReadingService.word_sink(&mut dict, &mut buf);
    ImportsService::new(
        &crate::fixtures::contract::QuietKit,
        &crate::name_facts(crate::fixtures::contract::QuietKit),
    )
    .import_source(&file, &mut sink, Position::from(0_u32))
    .is_none()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
