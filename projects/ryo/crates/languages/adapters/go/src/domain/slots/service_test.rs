//! Tests for `SlotsService`.

use super::interface::SlotsServicePort;
use super::types::{FieldSlot, Referencing};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::service::{node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, tree_of, walked};
use ryo_language::{ByteSlice, Count, FileId, Offset, Position};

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
    let mut table =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = ryo_language::TreeRead::writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut *builder,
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
    let built = ryo_language::TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"x".as_slice()),
        file: FileId::from(0_u32),
    };
    let ident = Position::from(1_u32);
    let slots = super::factory::new(
        QuietKit,
        crate::fixtures::contracts::names(),
        crate::domain::assignments::factory::new(
            QuietKit,
            crate::domain::string_token::factory::new(QuietKit),
            crate::domain::scope_lookup::factory::new(QuietKit),
        ),
        crate::domain::definitions::types::DeclarationReaders {
            fields: crate::domain::fields::factory::new(QuietKit),
            scopes: crate::domain::scope_lookup::factory::new(QuietKit),
            signatures: crate::domain::signature_lookup::factory::new(QuietKit),
            specs: crate::domain::spec_lookup::factory::new(QuietKit),
        },
    );
    (slots.slot_of(&tree, ident), slots.referencing(&tree, ident))
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::fixtures::contracts::names(),
        crate::domain::assignments::factory::new(
            QuietKit,
            crate::domain::string_token::factory::new(QuietKit),
            crate::domain::scope_lookup::factory::new(QuietKit),
        ),
        crate::domain::definitions::types::DeclarationReaders {
            fields: crate::domain::fields::factory::new(QuietKit),
            scopes: crate::domain::scope_lookup::factory::new(QuietKit),
            signatures: crate::domain::signature_lookup::factory::new(QuietKit),
            specs: crate::domain::spec_lookup::factory::new(QuietKit),
        },
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SlotsServicePort) {
    let source = b"package p\nfunc f() { x := first; x = second }\n";
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);
    let node = |kind, index| position(&tree, Kind::Node(kind), index);
    let seeded = crate::fixtures::reading::seeded(["first", "x", "second"]);
    let [first, x, second] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
    let words = crate::fixtures::reading::words(&mut dictionary, &mut scratch);
    let declared = node(Node::Ident, 2);
    let assigned = node(Node::Ident, 4);
    let reference = |at, target| ryo_language::ReferenceRow {
        occurrence: node_cell(&tree, at),
        owner: node_cell(&tree, node(Node::FuncDecl, 0)),
        target,
        file: tree.file,
        span: span_of(&tree, at),
    };
    let initial = reference(node(Node::Ident, 3), first);
    let write = reference(assigned, x);
    let value = reference(node(Node::Ident, 5), second);
    assert_eq!(service.slot_of(&tree, declared), FieldSlot::Declares);
    assert_eq!(service.slot_of(&tree, assigned), FieldSlot::Uses);
    assert_eq!(service.referencing(&tree, declared), Referencing::Other);
    assert_eq!(service.referencing(&tree, assigned), Referencing::Used);
    assert_eq!(
        service.reference_rows(&tree, &words).collect::<Vec<_>>(),
        [initial, write, value]
    );
}
