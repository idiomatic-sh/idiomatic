//! Verify specs against parsed Go source.
use super::interface::SpecsServicePort;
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
        crate::domain::spec_lookup::factory::new(QuietKit),
        crate::domain::go_names::service::GoNamesService,
    ));
    let service = super::factory::new(
        QuietKit,
        crate::domain::spec_lookup::factory::new(QuietKit),
        crate::domain::go_names::service::GoNamesService,
    );
    run(CASES, Word::Succeeds, |source| {
        let table = tree_of(source);
        let tree = walked(&table, source);

        let mut dictionary = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
        let words = crate::fixtures::reading::words(&mut dictionary, &mut scratch);

        Ok(service.resolves_rows(&tree, &words).count())
    });
}

fn check(projection: &impl SpecsServicePort) {
    let source = b"package p\ntype T struct{}\nvar x T\n";
    let table = tree_of(source);
    let tree = walked(&table, source);
    let node = |kind, index| position(&tree, Kind::Node(kind), index);

    let mut dictionary = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
    );
    let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
    let words = crate::fixtures::reading::words(&mut dictionary, &mut scratch);

    let [name] = crate::fixtures::reading::symbols(["T"]);
    let occurrence = node(Node::Ident, 3);
    let resolved = ryo_language::ResolvesRow {
        occurrence: node_cell(&tree, occurrence),
        owner: node_cell(&tree, node(Node::File, 0)),
        name,
        definition: node_cell(&tree, node(Node::TypeSpec, 0)),
        file: tree.file,
        span: span_of(&tree, occurrence),
    };
    assert_eq!(
        projection.resolves_rows(&tree, &words).collect::<Vec<_>>(),
        [resolved]
    );
}
