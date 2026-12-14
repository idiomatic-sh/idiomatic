//! Tests for `SlotsService`.

use super::interface::Slots as _;
use super::types::{FieldSlot, Referencing};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, finished, writer};

type Input = Node;
type Value = (FieldSlot, Referencing);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("file_package_ident_is_elsewhere"),
        word: Word::Succeeds,
        input: || Node::File,
        expect: Expect::Value((FieldSlot::Elsewhere, Referencing::Other)),
    },
    Case {
        name: CaseName("expr_stmt_ident_is_used"),
        word: Word::Succeeds,
        input: || Node::ExprStmt,
        expect: Expect::Value((FieldSlot::Uses, Referencing::Used)),
    },
];

fn subject(parent_kind: Input) -> Value {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(parent_kind), Offset::from(0_u32));
    out.enter(Kind::Node(Node::Ident), Offset::from(0_u32));
    out.token(
        Kind::Token(Token::Ident),
        Offset::from(0_u32),
        Offset::from(1_u32),
        None,
    );
    out.leave(Offset::from(1_u32));
    out.leave(Offset::from(1_u32));
    let built = finished(&mut builder);
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"x".as_slice()),
        file: FileId::from(0_u32),
    };
    let ident = Position::from(1_u32);
    let slots = super::factory::new(
        QuietKit,
        GoNamesService,
        crate::domain::definitions::types::DeclarationReaders {
            roles: crate::domain::roles::factory::new(
                QuietKit,
                crate::domain::siblings::factory::new(QuietKit),
            ),
            scopes: crate::domain::scopes::factory::new(QuietKit),
            signatures: crate::domain::signatures::factory::new(QuietKit, GoNamesService),
            specs: crate::domain::specs::factory::new(QuietKit, GoNamesService),
        },
    );
    (slots.slot_of(&tree, ident), slots.referencing(&tree, ident))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
