//! Verify that a read-only scope replacement controls function ownership.

use super::super::definitions;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::definitions::interface::Definitions as _;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::{nodes::types::Node, syntax::types::Kind};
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
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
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

fn subject(input: Input) -> Value {
    use crate::fixtures::reading::{position, tree_of, walked};
    let source = input.as_bytes();
    let table = tree_of(source);
    let tree = walked(&table, source);
    let function = position(&tree, Kind::Node(Node::FuncDecl), 0);
    let declaration = definitions(SelfOwned)
        .function_declaration(&tree, function)
        .expect("named function");

    assert_ne!(declaration.owner, Position::from(0_u32));
    declaration.owner == function
}
