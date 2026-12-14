//! Tests for `SpecsService`.

use super::interface::SpecsServicePort;
use super::types::{Declares, Underlying};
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
    let service = super::factory::new(QuietKit, crate::domain::go_names::service::GoNamesService);
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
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
        service.declares(&tree, spec),
        service.underlying(&tree, spec),
    )
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::go_names::service::GoNamesService,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SpecsServicePort) {
    use ryo_language::{Cells as _, CellsService};
    let source = b"package p\nimport alias \"net\"\ntype T = int\nvar x, y T\n";
    let table = tree_of(source);
    let tree = walked(&table, source);
    let node = |kind, i| position(&tree, Kind::Node(kind), i);
    let values = node(Node::ValueSpec, 0);
    let alias = node(Node::TypeSpec, 0);
    let import = node(Node::ImportSpec, 0);
    let ident = |i| node(Node::Ident, i);
    assert_eq!(service.declares(&tree, values), Some(Declares::Variables));
    assert_eq!(
        service.names(&tree, values).collect::<Vec<_>>(),
        [ident(4), ident(5)]
    );
    assert_eq!(service.value_type(&tree, values), Some(ident(6)));
    assert_eq!(service.declared_type(&tree, alias), Some(ident(3)));
    assert_eq!(service.underlying(&tree, alias), Underlying::Alias);
    assert_eq!(service.name(&tree, alias), Some(ident(2)));
    assert_eq!(service.import_name(&tree, import), Some(ident(1)));
    assert_eq!(
        service.import_path(&tree, import),
        Some(node(Node::BasicLit, 0))
    );
    assert_eq!(service.written_as_type(&tree, ident(6)), Some(ident(6)));
    assert_eq!(
        service.holder(&tree, ident(3)),
        CellsService.node_id(tree.file, alias)
    );
}
