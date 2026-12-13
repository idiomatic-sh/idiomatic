//! Tests for `SpecsService`.

use super::interface::Specs as _;
use super::types::{Declares, Underlying};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::Output as _;
use crate::domain::file_view::types::GoTreeWriter;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, finished, writer};

type Input = Token;
type Value = (Option<Declares>, Underlying);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("classifies_type_alias_spec_under_type_gen_decl"),
    word: Word::Succeeds,
    input: || Token::Type,
    expect: Expect::Value((Some(Declares::Types), Underlying::Alias)),
}];

fn subject(keyword: Input) -> Value {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(Node::GenDecl), Offset::from(0_u32));
    out.token(
        Kind::Token(keyword),
        Offset::from(0_u32),
        Offset::from(4_u32),
        None,
    );
    out.enter(Kind::Node(Node::TypeSpec), Offset::from(5_u32));
    out.token(
        Kind::Token(Token::Assign),
        Offset::from(7_u32),
        Offset::from(8_u32),
        None,
    );
    out.leave(Offset::from(12_u32));
    out.leave(Offset::from(12_u32));
    let built = finished(&mut builder);
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"type A = int".as_slice()),
        file: FileId::from(0_u32),
    };
    let spec = Position::from(1_u32);
    (
        crate::fixtures::contracts::readers()
            .specs
            .declares(&tree, spec),
        crate::fixtures::contracts::readers()
            .specs
            .underlying(&tree, spec),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
