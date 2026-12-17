//! Verify signatures against parsed Go source.

use super::interface::SignaturesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::GoFillScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::Element;
use ryo_language::FrozenDictionary;
use ryo_language::FunctionRow;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::ParameterKind;
use ryo_language::ParameterRow;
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
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn subject(source: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::signature_lookup::factory::new(QuietKit),
        crate::fixtures::contracts::names(),
    );
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);

    let mut dictionary = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut scratch = GoFillScratch::default();
    let words = reading::words(&mut dictionary, &mut scratch);

    service.function_rows(&tree, &words).count()
}

fn check(projection: &impl SignaturesServicePort) {
    let source = b"package p\nfunc f(a int) {}\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);

    let seeded = reading::seeded(["parameter", "a", "f"]);
    let [refinement, parameter_name, function_name] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = GoFillScratch::default();
    let words = reading::words(&mut dictionary, &mut scratch);

    let function = node(Node::FuncDecl, 0);
    let parameter = node(Node::Ident, 2);
    let declared = FunctionRow {
        id: reading::node_cell(&tree, function),
        name: function_name,
        file: tree.file,
        span: Element::from((tree.table, function)).span,
    };
    let argument = ParameterRow {
        id: reading::node_cell(&tree, parameter),
        name: parameter_name,
        kind: ParameterKind::Positional,
        refinement,
        ordinal: Integer::from(0_i64),
        owner: declared.id,
        file: tree.file,
        span: Element::from((tree.table, parameter)).span,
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
