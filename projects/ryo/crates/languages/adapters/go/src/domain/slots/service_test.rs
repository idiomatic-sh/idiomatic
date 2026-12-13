//! Tests for `SlotsService`.

use super::interface::Slots as _;
use super::types::{FieldSlot, Referencing};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::definitions::interface::Definitions as _;
use crate::domain::definitions::types::Binding;
use crate::domain::file_view::interface::Output as _;
use crate::domain::file_view::types::GoTreeWriter;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, finished, writer};

type Input = Node;
type Value = (FieldSlot, Referencing, Binding);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("file_package_ident_is_elsewhere"),
        word: Word::Succeeds,
        input: || Node::File,
        expect: Expect::Value((FieldSlot::Elsewhere, Referencing::Other, Binding::Other)),
    },
    Case {
        name: CaseName("expr_stmt_ident_is_used"),
        word: Word::Succeeds,
        input: || Node::ExprStmt,
        expect: Expect::Value((FieldSlot::Uses, Referencing::Used, Binding::Other)),
    },
    Case {
        name: CaseName("type_spec_name_is_a_binding_not_a_use"),
        word: Word::Succeeds,
        input: || Node::TypeSpec,
        expect: Expect::Value((FieldSlot::Declares, Referencing::Other, Binding::Declared)),
    },
];

fn subject(parent_kind: Input) -> Value {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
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
    let readers = crate::fixtures::contracts::readers();
    let slots = readers.slots;
    (
        slots.slot_of(&tree, ident),
        slots.referencing(&tree, ident),
        readers
            .definitions
            .binding(&tree, Position::from(0_u32), ident),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
