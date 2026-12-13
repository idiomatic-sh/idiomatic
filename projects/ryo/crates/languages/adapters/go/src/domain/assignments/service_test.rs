//! Tests for `AssignmentsService`.

use super::interface::Assignments as _;
use super::service::AssignmentsService;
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
type Value = (usize, usize);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("splits_left_and_right_around_define_operator"),
    word: Word::Succeeds,
    input: || Token::Define,
    expect: Expect::Value((1, 1)),
}];

fn subject(op: Input) -> Value {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(Node::AssignStmt), Offset::from(0_u32));
    out.enter(Kind::Node(Node::Ident), Offset::from(0_u32));
    out.token(
        Kind::Token(Token::Ident),
        Offset::from(0_u32),
        Offset::from(1_u32),
        None,
    );
    out.leave(Offset::from(1_u32));
    out.token(
        Kind::Token(op),
        Offset::from(2_u32),
        Offset::from(4_u32),
        None,
    );
    out.enter(Kind::Node(Node::BasicLit), Offset::from(5_u32));
    out.token(
        Kind::Token(Token::Int),
        Offset::from(5_u32),
        Offset::from(6_u32),
        None,
    );
    out.leave(Offset::from(6_u32));
    out.leave(Offset::from(6_u32));
    let built = finished(&mut builder);
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"x := 1".as_slice()),
        file: FileId::from(0_u32),
    };
    let readers = crate::fixtures::contracts::readers();
    let assignments = AssignmentsService::new(
        crate::fixtures::contract::QuietKit,
        readers.names,
        readers.scopes,
    );
    let root = Position::from(0_u32);
    (
        assignments.left(&tree, root).count(),
        assignments.right(&tree, root).count(),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
