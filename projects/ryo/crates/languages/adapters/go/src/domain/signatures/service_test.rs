//! Tests for `SignaturesService`.

use super::interface::Signatures as _;
use super::types::Listing;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::Output as _;
use crate::domain::file_view::types::GoTreeWriter;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, finished, writer};

type Input = ();
type Value = Option<Listing>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("classifies_struct_field_list_as_members"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Some(Listing::Members)),
}];

fn subject((): Input) -> Value {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(Node::StructType), Offset::from(0_u32));
    out.token(
        Kind::Token(Token::Struct),
        Offset::from(0_u32),
        Offset::from(6_u32),
        None,
    );
    out.enter(Kind::Node(Node::FieldList), Offset::from(7_u32));
    out.leave(Offset::from(9_u32));
    out.leave(Offset::from(9_u32));
    let built = finished(&mut builder);
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"struct {}".as_slice()),
        file: FileId::from(0_u32),
    };
    crate::fixtures::contracts::readers()
        .signatures
        .listing(&tree, Position::from(1_u32))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
