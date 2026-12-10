//! Unit cases for `PatternsService`.

use super::interface::Patterns as _;
use super::service::PatternsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FileTree, Flag, Offset, Position, TreeWrite as _,
    finished, writer,
};
use strum::EnumCount as _;

type Input = ();
type Value = Flag;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("pattern_root_under_literal_is_not_nested"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Flag::Lowered),
}];

fn subject((): ()) -> Flag {
    let mut tree = FileTree::default();
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut builder = writer(&mut tree, kind_count);
    builder.enter_node(
        kind_bits(Kind::Node(Node::Literal)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.enter_node(
        kind_bits(Kind::Pattern(PatternNode::Pattern)),
        FieldCode::from(0_u16),
        Offset::from(1_u32),
    );
    builder.leave_node(Offset::from(2_u32));
    builder.leave_node(Offset::from(3_u32));
    let table = finished(&mut builder);
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&b"/a/"[..]),
        file: FileId::from(0_u32),
        model: &mut model,
        flow: None,
        patterns: &[],
        decoded: &decoded,
    };
    assert_eq!(
        PatternsService.carrier(&file, Position::from(1_u32)),
        Position::from(0_u32)
    );
    PatternsService.nested(&file, Position::from(1_u32))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
