//! Tests for `AssignmentsService`.
use super::interface::AssignmentsServicePort;
use super::types::Operator;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::{AssignsRow, ByteSlice, Count, FileId, FileTrees, Offset, Position, TreeRead};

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
    let mut table = FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut *builder,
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
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"x := 1".as_slice()),
        file: FileId::from(0_u32),
    };
    let service = super::factory::new(
        QuietKit,
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::scope_lookup::factory::new(QuietKit),
    );
    let root = Position::from(0_u32);
    (
        service.left(&tree, root).count(),
        service.right(&tree, root).count(),
    )
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::scope_lookup::factory::new(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl AssignmentsServicePort) {
    let source = b"package p\nfunc f() { x, y := 1, \"two\"; x += 2; y = \"end\" }\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);
    let statement = node(Node::AssignStmt, 0);
    let expected_operator = Some(Operator {
        at: reading::position(&tree, Kind::Token(Token::Define), 0),
        token: Token::Define,
    });
    let x = node(Node::Ident, 2);
    let y = node(Node::Ident, 3);
    let number = node(Node::BasicLit, 0);
    let text = node(Node::BasicLit, 1);
    let end = node(Node::BasicLit, 3);
    let owner = syntax::node_cell(&tree, node(Node::FuncDecl, 0));
    let declaration = AssignsRow {
        occurrence: syntax::node_cell(&tree, statement),
        binding: syntax::node_cell(&tree, y),
        value: syntax::node_cell(&tree, text),
        owner,
        file: tree.file,
        span: syntax::span_of(&tree, text),
    };
    let update = AssignsRow {
        occurrence: syntax::node_cell(&tree, node(Node::AssignStmt, 2)),
        binding: syntax::node_cell(&tree, node(Node::Ident, 5)),
        value: syntax::node_cell(&tree, end),
        owner,
        file: tree.file,
        span: syntax::span_of(&tree, end),
    };
    assert_eq!(service.operator(&tree, statement), expected_operator);
    assert_eq!(service.left(&tree, statement).collect::<Vec<_>>(), [x, y]);
    assert_eq!(
        service.right(&tree, statement).collect::<Vec<_>>(),
        [number, text]
    );
    assert_eq!(
        service.statement_rows(&tree).collect::<Vec<_>>(),
        [declaration, update]
    );
}
