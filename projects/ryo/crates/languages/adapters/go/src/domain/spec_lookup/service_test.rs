//! Tests for `SpecLookupService`.

use super::interface::SpecLookupServicePort;
use super::types::{Declares, Underlying};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::CellsServicePort as _;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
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
    let service = super::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit));
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::GenDecl)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(keyword)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        Offset::from(4_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::TypeSpec)),
        FieldCode::from(0_u16),
        Offset::from(5_u32),
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(Token::Assign)),
        FieldCode::from(0_u16),
        Offset::from(7_u32),
        Offset::from(8_u32),
    );
    out.leave_node(Offset::from(12_u32));
    out.leave_node(Offset::from(12_u32));
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        lexical: None,
        table: built,
        source: ByteSlice::from(b"type A = int".as_slice()),
        file: FileId::from(0_u32),
    };
    let spec = Position::from(1_u32);
    (
        Option::from(service.declares(&tree, spec)),
        service.underlying(&tree, spec),
    )
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::cells(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SpecLookupServicePort) {
    let source = b"package p\nimport alias \"net\"\ntype T = int\nvar x, y T\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, i| reading::position(&tree, Kind::Node(kind), i);
    let values = node(Node::ValueSpec, 0);
    let alias = node(Node::TypeSpec, 0);
    let import = node(Node::ImportSpec, 0);
    let ident = |i| node(Node::Ident, i);
    assert_eq!(
        service.declares(&tree, values),
        super::types::SpecDeclaration::Present(Declares::Variables)
    );
    assert_eq!(
        service.names(&tree, values).collect::<Vec<_>>(),
        [ident(4), ident(5)]
    );
    assert_eq!(
        service.value_type(&tree, values),
        super::types::SpecNode::Present(ident(6))
    );
    assert_eq!(
        service.declared_type(&tree, alias),
        super::types::SpecNode::Present(ident(3))
    );
    assert_eq!(service.underlying(&tree, alias), Underlying::Alias);
    assert_eq!(
        service.name(&tree, alias),
        super::types::SpecNode::Present(ident(2))
    );
    assert_eq!(
        service.import_name(&tree, import),
        super::types::SpecNode::Present(ident(1))
    );
    assert_eq!(
        service.import_path(&tree, import),
        super::types::SpecNode::Present(node(Node::BasicLit, 0))
    );
    assert_eq!(
        service.written_as_type(&tree, ident(6)),
        super::types::SpecNode::Present(ident(6))
    );
    assert_eq!(
        service.holder(&tree, ident(3)),
        ryo_provider_fixtures::cells(QuietKit).node_id(tree.file, alias)
    );
}
