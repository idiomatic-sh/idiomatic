//! Tests for `SlotsService`.

use super::interface::SlotsServicePort;
use super::types::{FieldSlot, Referencing};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::file_view::types::{GoFillScratch, WalkedTree};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::ReferenceRow;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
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
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(parent_kind)),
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
    out.leave_node(Offset::from(1_u32));
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        lexical: None,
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
            crate::domain::scope_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
        ),
        DeclarationReaders {
            fields: crate::domain::fields::factory::new(QuietKit),
            scopes: crate::domain::scope_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
            signatures: crate::domain::signature_lookup::factory::new(QuietKit),
            specs: crate::domain::spec_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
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
            crate::domain::scope_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
        ),
        DeclarationReaders {
            fields: crate::domain::fields::factory::new(QuietKit),
            scopes: crate::domain::scope_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
            signatures: crate::domain::signature_lookup::factory::new(QuietKit),
            specs: crate::domain::spec_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
        },
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl SlotsServicePort) {
    let source = b"package p\nfunc f() { x := first; x = second }\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);
    let seeded = reading::seeded(["first", "x", "second"]);
    let [first, x, second] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = GoFillScratch::default();
    let words = reading::words(&mut dictionary, &mut scratch);
    let declared = node(Node::Ident, 2);
    let assigned = node(Node::Ident, 4);
    let reference = |at, target| ReferenceRow {
        occurrence: reading::node_cell(&tree, at),
        owner: reading::node_cell(&tree, node(Node::FuncDecl, 0)),
        target,
        file: tree.file,
        span: Element::from((tree.table, at)).span,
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
