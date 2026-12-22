//! Tests for `DefinitionsService`.

use super::interface::DefinitionsServicePort;
use super::types::DeclarationShape;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
mod function_owner_comes_from_supplied_scopes;
mod worker_uses_selected_tokens_for_assignments_and_literals;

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

fn subject(service: &impl DefinitionsServicePort, node: Input) -> Value {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(node)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.leave_node(Offset::from(0_u32));
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        lexical: None,
        table: built,
        source: ByteSlice::from(b"".as_slice()),
        file: FileId::from(0_u32),
    };
    service.shape(&tree, Position::from(0_u32))
}

fn definitions(
    scopes: impl ScopeLookupServicePort + Send + Sync + 'static,
) -> impl DefinitionsServicePort {
    super::factory::new(
        QuietKit,
        crate::fixtures::contracts::names(),
        crate::domain::string_token::factory::new(QuietKit),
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
            scopes,
            signatures: crate::domain::signature_lookup::factory::new(QuietKit),
            specs: crate::domain::spec_lookup::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
            ),
        },
    )
}

#[test]
fn succeeds() {
    let service = definitions(crate::domain::scope_lookup::factory::new(
        QuietKit,
        ryo_provider_fixtures::cells(QuietKit),
    ));
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

fn check(service: &impl DefinitionsServicePort) {
    assert_eq!(subject(service, Node::TypeSpec), DeclarationShape::Type);
}
