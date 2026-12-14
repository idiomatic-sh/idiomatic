//! The `imports` service's cases, on trees written by hand: the leaves of a `use`, each by its text.

use crate::domain::imports::interface::ImportsServicePort as _;
use crate::domain::nodes::types::Node;
use ryo_language::{Position, Tree};

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::{end, kind, start};
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

/// The source of a `use`.
type Input = &'static str;
/// The text of each leaf, in source order.
type Value = &'static [&'static str];
type Failure = ();

/// The text of the element at `at`.
fn text(tree: &Tree<'_>, at: Position) -> &'static str {
    let (from, to) = (
        usize::try_from(u32::from(start(tree, at))).unwrap_or(0),
        usize::try_from(u32::from(end(tree, at))).unwrap_or(0),
    );
    let source: &[u8] = tree.source.into();
    Box::leak(
        String::from_utf8_lossy(source.get(from..to).unwrap_or_default())
            .into_owned()
            .into_boxed_str(),
    )
}

fn subject(source: Input) -> Result<Value, Failure> {
    let (elements, _symbols, _) =
        table_of(&tree_of(source).expect("a tree is written for the source"));
    let tree = Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(0),
    };
    let root =
        ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
            .find(|at| kind(&tree, *at) == Kind::Node(Node::UseTree))
            .ok_or(())?;
    let found: Vec<&'static str> = super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::factory::file_view(
            crate::fixtures::contract::QuietKit,
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
        crate::domain::references::factory::new(
            crate::fixtures::contract::QuietKit,
            crate::factory::file_view(
                crate::fixtures::contract::QuietKit,
                ryo_language::ElementReadsService,
            ),
            ryo_language::ElementReadsService,
            ryo_language::CellsService,
            ryo_language::NamesService,
            crate::domain::scopes::service::ScopesService,
        ),
        super::types::ImportNames {
            names: ryo_language::NamesService,
            table: ryo_language::SymbolTableService,
        },
    )
    .leaves(tree, root)
    .map(|leaf| text(&tree, leaf))
    .collect();
    Ok(Box::leak(found.into_boxed_slice()))
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_group_has_a_leaf_for_each_name"),
        word: Word::Succeeds,
        input: || "use a::{b, c, d};",
        expect: Expect::Value(&["b", "c", "d"]),
    },
    Case {
        name: CaseName("a_plain_use_is_its_own_leaf"),
        word: Word::Succeeds,
        input: || "use a::b;",
        expect: Expect::Value(&["a::b"]),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
