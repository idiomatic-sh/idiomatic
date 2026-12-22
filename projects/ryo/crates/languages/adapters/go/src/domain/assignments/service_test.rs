//! Tests for `AssignmentsService`.

use super::interface::AssignmentsServicePort;
use super::types::{AssignmentOperator, Operator};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::AssignsRow;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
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
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::AssignStmt)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Ident)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(Token::Ident)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    out.leave_node(Offset::from(1_u32));
    out.token(
        syntax_types::kind_bits(Kind::Token(op)),
        FieldCode::from(0_u16),
        Offset::from(2_u32),
        Offset::from(4_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::BasicLit)),
        FieldCode::from(0_u16),
        Offset::from(5_u32),
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(Token::Int)),
        FieldCode::from(0_u16),
        Offset::from(5_u32),
        Offset::from(6_u32),
    );
    out.leave_node(Offset::from(6_u32));
    out.leave_node(Offset::from(6_u32));
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        lexical: None,
        table: built,
        source: ByteSlice::from(b"x := 1".as_slice()),
        file: FileId::from(0_u32),
    };
    let service = super::factory::new(
        QuietKit,
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::scope_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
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
        crate::domain::scope_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl AssignmentsServicePort) {
    let source = b"package p\nfunc f() { x, y := 1, \"two\"; x += 2; y = \"end\" }\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);
    let statement = node(Node::AssignStmt, 0);
    let expected_operator = AssignmentOperator::Present(Operator {
        at: reading::position(&tree, Kind::Token(Token::Define), 0),
        token: Token::Define,
    });
    let x = node(Node::Ident, 2);
    let y = node(Node::Ident, 3);
    let number = node(Node::BasicLit, 0);
    let text = node(Node::BasicLit, 1);
    let end = node(Node::BasicLit, 3);
    let owner = reading::node_cell(&tree, node(Node::FuncDecl, 0));
    let declaration = AssignsRow {
        occurrence: reading::node_cell(&tree, statement),
        binding: reading::node_cell(&tree, y),
        value: reading::node_cell(&tree, text),
        owner,
        file: tree.file,
        span: Element::from((tree.table, text)).span,
    };
    let update = AssignsRow {
        occurrence: reading::node_cell(&tree, node(Node::AssignStmt, 2)),
        binding: reading::node_cell(&tree, node(Node::Ident, 5)),
        value: reading::node_cell(&tree, end),
        owner,
        file: tree.file,
        span: Element::from((tree.table, end)).span,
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
