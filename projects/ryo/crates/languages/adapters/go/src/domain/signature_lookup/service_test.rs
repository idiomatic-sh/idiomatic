//! Tests for `SignatureLookupService`.

use super::interface::SignatureLookupServicePort;
use super::types::Listing;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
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
    let service = super::factory::new(QuietKit);
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::StructType)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(Token::Struct)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        Offset::from(6_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::FieldList)),
        FieldCode::from(0_u16),
        Offset::from(7_u32),
    );
    out.leave_node(Offset::from(9_u32));
    out.leave_node(Offset::from(9_u32));
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        lexical: None,
        table: built,
        source: ByteSlice::from(b"struct {}".as_slice()),
        file: FileId::from(0_u32),
    };
    Option::from(service.listing(&tree, Position::from(1_u32)))
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SignatureLookupServicePort) {
    let source = b"package p\nfunc f(a, b int) {}\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, i| reading::position(&tree, Kind::Node(kind), i);
    let function = node(Node::FuncDecl, 0);
    let list = node(Node::FieldList, 0);
    assert_eq!(
        service.signature(&tree, function),
        super::types::Signature {
            name: Some(node(Node::Ident, 1)),
            parameters: Some(list),
            body: Some(node(Node::BlockStmt, 0)),
            ..Default::default()
        }
    );
    assert_eq!(
        service.callable(&tree, Position::from(0_u32)),
        super::types::OwningCallable::Absent
    );
    assert_eq!(
        service.listing(&tree, list),
        super::types::FieldListing::Present(Listing::Parameters)
    );
    assert_eq!(
        service.callable(&tree, list),
        super::types::OwningCallable::Present(super::types::Callable { callable: function })
    );
}
