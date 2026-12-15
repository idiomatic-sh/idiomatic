//! Verify signatures against parsed Go source.
use super::interface::SignaturesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};

use crate::domain::nodes::types::Node;

use crate::domain::syntax::service::{node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, tree_of, walked};

type Input = &'static [u8];
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("signatures_populated"),
        word: Word::Succeeds,
        input: || b"package p\nfunc f(a int) {}\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("signatures_boundary"),
        word: Word::Succeeds,
        input: || b"package p\nvar x = func() {}\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::signature_lookup::factory::new(QuietKit),
        crate::fixtures::contracts::names(),
    ));
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn subject(source: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::signature_lookup::factory::new(QuietKit),
        crate::fixtures::contracts::names(),
    );
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);

    let mut dictionary = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
    );
    let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
    let words = crate::fixtures::reading::words(&mut dictionary, &mut scratch);

    service.function_rows(&tree, &words).count()
}

fn check(projection: &impl SignaturesServicePort) {
    let source = b"package p\nfunc f(a int) {}\n";
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);
    let node = |kind, index| position(&tree, Kind::Node(kind), index);

    let seeded = crate::fixtures::reading::seeded(["parameter", "a", "f"]);
    let [refinement, parameter_name, function_name] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
    let words = crate::fixtures::reading::words(&mut dictionary, &mut scratch);

    let function = node(Node::FuncDecl, 0);
    let parameter = node(Node::Ident, 2);
    let declared = ryo_language::FunctionRow {
        id: node_cell(&tree, function),
        name: function_name,
        file: tree.file,
        span: span_of(&tree, function),
    };
    let argument = ryo_language::ParameterRow {
        id: node_cell(&tree, parameter),
        name: parameter_name,
        kind: ryo_language::ParameterKind::Positional,
        refinement,
        ordinal: ryo_language::Integer::from(0_i64),
        owner: declared.id,
        file: tree.file,
        span: span_of(&tree, parameter),
    };
    assert_eq!(
        projection.function_rows(&tree, &words).collect::<Vec<_>>(),
        [declared]
    );
    assert_eq!(
        projection.parameter_rows(&tree, &words).collect::<Vec<_>>(),
        [argument]
    );
}
