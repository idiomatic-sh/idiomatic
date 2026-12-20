//! Verify that a read-only scope replacement controls function ownership.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::definitions::interface::DefinitionsServicePort as _;
use crate::domain::definitions::types::FoundDeclaration;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::scope_lookup::types::Scopeness;
use crate::domain::syntax::types::Kind;
use crate::fixtures::reading;
use ryo_language::NodeId;
use ryo_language::Position;
type Input = &'static str;
type Value = bool;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("self_owned_function"),
    word: Word::Succeeds,
    input: || "package p\nfunc f() {}\n",
    expect: Expect::Value(true),
}];
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Give each declaration its own scope, without implementing any row writer.
struct SelfOwned;

impl ScopeLookupServicePort for SelfOwned {
    fn node(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        reading::node_cell(tree, at)
    }
    fn scopeness(&self, _kind: Kind) -> Scopeness {
        Scopeness::Scope
    }
    fn enclosing(&self, _tree: &WalkedTree<'_>, at: Position) -> Position {
        at
    }
    fn owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.node(tree, at)
    }
    fn scope_owner(&self, tree: &WalkedTree<'_>, at: Position) -> NodeId {
        self.owner(tree, at)
    }
}

fn subject(input: Input) -> Value {
    let source = input.as_bytes();
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let function = reading::position(&tree, Kind::Node(Node::FuncDecl), 0);
    let FoundDeclaration::Present(declaration) =
        super::super::definitions(SelfOwned).function_declaration(&tree, function)
    else {
        panic!("named function");
    };

    assert_ne!(declaration.owner, Position::from(0_u32));
    declaration.owner == function
}
