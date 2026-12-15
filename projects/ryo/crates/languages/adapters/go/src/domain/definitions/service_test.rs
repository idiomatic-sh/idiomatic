//! Tests for `DefinitionsService`.

use super::interface::Definitions as _;
mod function_owner_comes_from_supplied_scopes;
mod worker_uses_selected_tokens_for_assignments_and_literals;
use super::types::DeclarationShape;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position};

type Input = Node;
type Value = DeclarationShape;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("func_decl_has_function_shape"),
        word: Word::Succeeds,
        input: || Node::FuncDecl,
        expect: Expect::Value(DeclarationShape::Function),
    },
    Case {
        name: CaseName("type_spec_has_type_shape"),
        word: Word::Succeeds,
        input: || Node::TypeSpec,
        expect: Expect::Value(DeclarationShape::Type),
    },
    Case {
        name: CaseName("block_stmt_has_nothing_shape"),
        word: Word::Succeeds,
        input: || Node::BlockStmt,
        expect: Expect::Value(DeclarationShape::Nothing),
    },
];

fn subject(node: Input) -> Value {
    let mut table =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = ryo_language::TreeRead::writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut *builder,
    };
    out.enter(Kind::Node(node), Offset::from(0_u32));
    out.leave(Offset::from(0_u32));
    let built = ryo_language::TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"".as_slice()),
        file: FileId::from(0_u32),
    };
    definitions(crate::domain::scope_lookup::factory::new(QuietKit))
        .shape(&tree, Position::from(0_u32))
}

fn definitions(
    scopes: impl crate::domain::scope_lookup::interface::ScopeLookupServicePort + Send + Sync + 'static,
) -> impl super::interface::Definitions {
    super::factory::new(
        QuietKit,
        crate::fixtures::contracts::names(),
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::assignments::factory::new(
            QuietKit,
            crate::domain::string_token::factory::new(QuietKit),
            crate::domain::scope_lookup::factory::new(QuietKit),
        ),
        crate::domain::definitions::types::DeclarationReaders {
            fields: crate::domain::fields::factory::new(QuietKit),
            scopes,
            signatures: crate::domain::signature_lookup::factory::new(QuietKit),
            specs: crate::domain::spec_lookup::factory::new(QuietKit),
        },
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
