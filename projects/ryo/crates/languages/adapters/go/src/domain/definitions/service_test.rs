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
    definitions(crate::domain::scope_lookup::factory::new(QuietKit))
        .shape(&tree, Position::from(0_u32))
}

fn definitions(
    scopes: impl crate::domain::scope_lookup::interface::ScopeLookupServicePort + Send + Sync + 'static,
) -> impl super::interface::Definitions {
    super::factory::new(
        QuietKit,
        GoNamesService,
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
    worker_uses_selected_tokens_for_assignments_and_literals();
    function_owner_comes_from_supplied_scopes();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Only recognize raw string literals, so each source has both accepted and rejected strings.
#[derive(Clone)]
struct RawStrings<T>(T);

impl<T: crate::domain::string_token::interface::StringTokenServicePort>
    crate::domain::string_token::interface::StringTokenServicePort for RawStrings<T>
{
    fn string_token(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        self.0.string_token(tree, at).filter(|token| {
            crate::domain::syntax::service::written(tree, *token)
                .0
                .starts_with('`')
        })
    }
}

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
        |kit| RawStrings(crate::domain::string_token::factory::new(kit)),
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

/// Give each declaration its own scope, without implementing any row writer.
struct SelfOwned;

impl crate::domain::scope_lookup::interface::ScopeLookupServicePort for SelfOwned {
    fn scopeness(&self, _kind: Kind) -> crate::domain::scope_lookup::types::Scopeness {
        crate::domain::scope_lookup::types::Scopeness::Scope
    }
    fn enclosing(
        &self,
        _tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        at
    }
    fn owner(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ryo_language::NodeId {
        use ryo_language::Cells as _;
        ryo_language::CellsService.node_id(tree.file, at)
    }
    fn scope_owner(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ryo_language::NodeId {
        self.owner(tree, at)
    }
}

fn function_owner_comes_from_supplied_scopes() {
    use crate::fixtures::reading::{position, tree_of, walked};
    let source = b"package p\nfunc f() {}\n";
    let table = tree_of(source);
    let tree = walked(&table, source);
    let function = position(&tree, Kind::Node(Node::FuncDecl), 0);
    let declaration = definitions(SelfOwned)
        .function_declaration(&tree, function)
        .expect("named function");
    assert_eq!(declaration.owner, function);
    assert_ne!(declaration.owner, Position::from(0_u32));
}
