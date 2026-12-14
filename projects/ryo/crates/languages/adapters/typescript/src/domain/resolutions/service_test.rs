//! Unit cases for `ResolutionsService`.

use super::interface::ResolutionsServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TokenSpellings, TypeScriptFile};
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, Offset, Position, TreeWrite as _, finished, writer,
};
use strum::EnumCount as _;

type Input = ();
type Value = Option<u32>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("type_reference_with_identifier_child_returns_plain_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Some(2_u32)),
}];

fn subject((): ()) -> Option<u32> {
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
    builder.enter_node(
        kind_bits(Kind::Node(Node::TSTypeReference)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.enter_node(
        kind_bits(Kind::Node(Node::Identifier)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(1_u32));
    builder.leave_node(Offset::from(1_u32));
    builder.leave_node(Offset::from(1_u32));
    let table = finished(&mut builder);
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&b"T"[..]),
        file: FileId::from(0_u32),
        model: &mut model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &decoded,
    };
    reader()
        .plain_type_name(&file, Position::from(1_u32))
        .map(u32::from)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::ResolutionsServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    let names = crate::domain::name_facts::factory::new(instruments, views.clone(), syntax.clone());
    let scopes = crate::domain::scopes::factory::new(
        instruments,
        views.clone(),
        syntax.clone(),
        names.clone(),
    );
    let bindings =
        crate::domain::bindings::factory::new(instruments, syntax.clone(), names.clone(), scopes);
    super::factory::new(instruments, views, syntax, names, bindings)
}
