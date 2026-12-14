//! Tests for `SignaturesService`.

use super::interface::SignaturesServicePort;
use super::types::Listing;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, tree_of, walked};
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
    let service = super::factory::new(QuietKit, crate::domain::go_names::service::GoNamesService);
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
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
    service.listing(&tree, Position::from(1_u32))
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::go_names::service::GoNamesService,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SignaturesServicePort) {
    let source = b"package p\nfunc f(a, b int) {}\n";
    let table = tree_of(source);
    let tree = walked(&table, source);
    let node = |kind, i| position(&tree, Kind::Node(kind), i);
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
    assert_eq!(service.callable(&tree, Position::from(0_u32)), None);
    assert_eq!(service.listing(&tree, list), Some(Listing::Parameters));
    assert_eq!(
        service.callable(&tree, list),
        Some(super::types::Callable { callable: function })
    );
}
