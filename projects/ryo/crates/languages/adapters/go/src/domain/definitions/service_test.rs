//! Tests for `DefinitionsService`.

use super::interface::Definitions as _;
use super::types::DeclarationShape;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, finished, writer};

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
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(node), Offset::from(0_u32));
    out.leave(Offset::from(0_u32));
    let built = finished(&mut builder);
    let tree = WalkedTree {
        table: built,
        source: ByteSlice::from(b"".as_slice()),
        file: FileId::from(0_u32),
    };
    super::factory::new(
        QuietKit,
        GoNamesService,
        GoNamesService,
        crate::domain::assignments::factory::new(
            QuietKit,
            GoNamesService,
            crate::domain::scopes::factory::new(QuietKit),
        ),
        crate::domain::definitions::types::DeclarationReaders {
            roles: crate::domain::roles::factory::new(
                QuietKit,
                crate::domain::siblings::factory::new(QuietKit),
            ),
            scopes: crate::domain::scopes::factory::new(QuietKit),
            signatures: crate::domain::signatures::factory::new(QuietKit, GoNamesService),
            specs: crate::domain::specs::factory::new(QuietKit, GoNamesService),
        },
    )
    .shape(&tree, Position::from(0_u32))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Only recognize raw string literals, so each source has both accepted and rejected strings.
struct RawStrings;

impl crate::domain::go_names::interface::StringTokenServicePort for RawStrings {
    fn string_token(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        GoNamesService.string_token(tree, at).filter(|token| {
            crate::domain::syntax::service::written(tree, *token)
                .0
                .starts_with('`')
        })
    }
}

#[test]
fn worker_uses_selected_tokens_for_assignments_and_literals() {
    use crate::inbound::use_cases::walk::fixtures::{Reader, all_columns};
    use crate::outbound::syntax::types::SyntaxSource;
    use ryo_language::{
        Assigns, Relation, RelationsItem as _, SourcePath, StringLiteral,
        WalkFactoryServicePort as _,
    };
    let ordinary = crate::fixtures::contracts::walk();
    let raw = crate::factory::build_walk(
        QuietKit,
        crate::domain::language::factory::new,
        || GoNamesService,
        || RawStrings,
    )
    .worker();
    let ordinary = Reader::new(ordinary, QuietKit);
    let raw = Reader::new(raw, QuietKit);
    for source in [
        "package p\nvar a, b = `raw`, \"quoted\"\n",
        "package p\nfunc f(){ a, b := \"quoted\", `raw` }\n",
    ] {
        for (relation, columns) in [
            (Relation::Assigns, Assigns::columns().len()),
            (Relation::StringLiteral, StringLiteral::columns().len()),
        ] {
            let request = || all_columns(Count::from(columns));
            let path = SourcePath::from("item.go");
            let Ok(all) = ordinary.fill(path, SyntaxSource(source.as_bytes()), relation, request())
            else {
                panic!("the Go walk must read the source")
            };
            let Ok(filtered) = raw.fill(path, SyntaxSource(source.as_bytes()), relation, request())
            else {
                panic!("the raw string walk must read the source")
            };
            assert_eq!(usize::from(all.rows), 2);
            assert_eq!(usize::from(filtered.rows), 1, "{relation:?}");
        }
    }
}
