//! Verify specs against parsed Go source.

use super::interface::SpecsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::GoFillScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::Element;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::ResolvesRow;
type Input = &'static [u8];
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("specs_populated"),
        word: Word::Succeeds,
        input: || b"package p\ntype T struct{}\nvar x T\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("specs_boundary"),
        word: Word::Succeeds,
        input: || b"package p\nvar x Missing\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::spec_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
        crate::fixtures::contracts::names(),
    ));
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn subject(source: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::spec_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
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

    service.resolves_rows(&tree, &words).count()
}

fn check(projection: &impl SpecsServicePort) {
    let source = b"package p\ntype T struct{}\nvar x T\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);

    let seeded = reading::seeded(["T"]);
    let [name] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = GoFillScratch::default();
    let words = reading::words(&mut dictionary, &mut scratch);

    let occurrence = node(Node::Ident, 3);
    let resolved = ResolvesRow {
        occurrence: reading::node_cell(&tree, occurrence),
        owner: reading::node_cell(&tree, node(Node::File, 0)),
        name,
        definition: reading::node_cell(&tree, node(Node::TypeSpec, 0)),
        file: tree.file,
        span: Element::from((tree.table, occurrence)).span,
    };
    assert_eq!(
        projection.resolves_rows(&tree, &words).collect::<Vec<_>>(),
        [resolved]
    );
}
