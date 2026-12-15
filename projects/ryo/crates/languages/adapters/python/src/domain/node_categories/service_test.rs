//! Check which kinds can be selected as expression children.
use super::interface::NodeCategoriesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::{Category, Node};

/// Input syntax kind.
type Input = Node;
/// Expected ASDL category.
type Value = Category;
/// Classification is total.
type Failure = ();

/// Both selectable names and non-expression children.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_name_is_an_expression"),
        word: Word::Succeeds,
        input: || Node::Name,
        expect: Expect::Value(Category::Expression),
    },
    Case {
        name: CaseName("an_argument_list_is_a_part"),
        word: Word::Succeeds,
        input: || Node::Arguments,
        expect: Expect::Value(Category::Part),
    },
    Case {
        name: CaseName("a_pass_is_a_statement"),
        word: Word::Succeeds,
        input: || Node::Pass,
        expect: Expect::Value(Category::Statement),
    },
];

/// Classify one node using the same service as the lazy child reader.
fn subject(node: Input) -> Value {
    super::factory::new(crate::fixtures::contract::QuietKit).category(node)
}

/// Assignment children retain source order and omit punctuation.
fn check(service: &impl NodeCategoriesServicePort) {
    use crate::fixtures::syntax_files::SyntaxFixture;
    use ryo_language::Position;
    let source = "x = y\n";
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        )),
    );
    let file = fixture.file();
    let expected = vec![Position::from(2), Position::from(3)];
    assert_eq!(service.category(Node::Name), Category::Expression);
    assert_eq!(
        service
            .expressions_of(&file, Position::from(1))
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        service
            .expressions_of(&file, Position::from(0))
            .collect::<Vec<_>>(),
        Vec::<Position>::new()
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(crate::fixtures::contract::QuietKit));
    measures_child_selection_on_each_worker();
    run(CASES, Word::Succeeds, |node| Ok(subject(node)));
}

/// Leaf calls can repeat within one fill. Count the selected leaf on each recorder independently.
#[derive(Clone, Debug, Default)]
struct Categories(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl ryo_language::Instruments for Categories {
    type Start = ();

    fn enter(&self, _point: ryo_language::PointName) {}

    fn leave(&self, _start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {}

    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}

    fn measure_leaf<T>(&self, point: ryo_language::PointName, operation: impl FnOnce() -> T) -> T {
        let output = operation();
        if point
            == ryo_language::PointName::from(concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::node_categories::service::NodeCategoriesService.category"
            ))
        {
            let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        output
    }
}

/// Exercise the linked worker and compare its complete output with the pinned rows.
fn verify_selection<Item>(relation: &'static str, files: &'static [(&'static str, &'static str)])
where
    Item: ryo_language::RelationsItem,
    ryo_language::CatalogMembership: From<[Item; 0]>,
{
    use crate::domain::relations::collections::relations::fixtures::contract::{self, Source};
    use std::sync::atomic::Ordering;
    let worker = Categories::default();
    let storage = Categories::default();
    let reader = crate::fixtures::contracts::probe(worker.clone(), storage.clone());
    let source = Source::Fixture(files, crate::fixtures::relations::named(relation));
    let rows = contract::check(source, |path, text| reader.reading::<Item>(path, text));
    assert!(rows > 0);
    assert!(
        worker.0.load(Ordering::SeqCst) > 0,
        "{relation} did not select children"
    );
    assert_eq!(storage.0.load(Ordering::SeqCst), 0);
}

/// Each linked item must use its worker recorder for child selection.
fn measures_child_selection_on_each_worker() {
    verify_selection::<ryo_language::Assigns>(
        "assigns",
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/assigns/input.py"),
        )],
    );
    verify_selection::<ryo_language::Annotates>(
        "annotates",
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/annotates/input.py"),
        )],
    );
    verify_selection::<ryo_language::StaticCall>(
        "static_call",
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/static_call/input.py"),
        )],
    );
}
