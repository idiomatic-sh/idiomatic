//! Original kind masks and the current file's grammar dictionary through Prepare and Run.
#![cfg(test)]
use crate::compare::types::Comparator;
use crate::compare::types::ExpressionColumn;
use crate::compare::types::ExpressionPair;
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::RowComparison;
use crate::compare::types::SourceAlias;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::CountMark;
use crate::operands::types::ProbeMark;
use crate::operands::types::RowCondition;
use crate::operands::types::SelectItem;
use crate::operands::types::SelectSource;
use crate::operands::types::SelectedColumns;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::PlanInput;
use crate::prepare::types::TreeForm;
use crate::prepare::types::TreeInput;
use crate::run::interface::RunServicePort;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::run::types::TextCarriage;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::scalar_selection::service_test::Remap;
use crate::stop_file::interface::StopFileServicePort as _;
use crate::stops::types::StopAnswer;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker;
use crate::test_worker::Work;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

const ORIGIN: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/kinds/test.rs";

fn column(name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: name.to_owned().into(),
    })
}
fn literal(text: &str) -> PlanExpression {
    PlanExpression::Literal(PlanConstant::Text(text.to_owned().into()))
}
fn compared(name: &str, comparator: Comparator, right: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        left: Box::new(column(name)),
        right: Box::new(literal(right)),
        comparator,
    })
}
fn called(name: &str, function: Function, right: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function,
        arguments: vec![column(name), literal(right)],
    })
}
fn not(expr: PlanExpression) -> PlanExpression {
    PlanExpression::Not(Box::new(expr))
}
fn both(left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::And(ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Compile once for the complete Elements row. Keep the output column order as authored.
fn prepared(
    condition: PlanExpression,
    kept: &[&str],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    prepared_with(condition, kept, crate::scalar_selection::factory::new(Off))
}

fn prepared_with<F>(
    condition: PlanExpression,
    kept: &[&str],
    functions: F,
) -> Work<
    impl TreeReadServicePort + use<F>,
    impl InternServicePort + use<F>,
    impl RunServicePort<Store> + use<F>,
>
where
    F: ScalarSelectionServicePort + Clone + Send + Sync,
{
    let fields = [
        ("id", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("text", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ];
    let shape = Shape::from(
        fields
            .map(|(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .to_vec(),
    );
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::Items(
            kept.iter()
                .map(|&name| SelectItem {
                    name: name.to_owned().into(),
                    value: column(name),
                })
                .collect::<Vec<_>>()
                .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let input = TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    };
    let tree = test_worker::empty_tree();
    let prefix = test_worker::prefix(Off, &tree);
    let symbols = crate::kernel_fixture::symbols(Off);
    let dictionary = symbols.layer(&FrozenDictionary::default());
    test_worker::with_evaluation(
        (tree, symbols, prefix),
        &[(&select, &[PlanInput::Tree(input)])],
        &[shape],
        vec![],
        Off,
        dictionary,
        test_worker::evaluation(functions, &Off),
    )
    .expect("valid Elements filter")
}

/// Provide the language-specific kind names and the exact original source bytes for a new file.
fn file(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
    names: &[&str],
    tokens: &[u16],
) {
    work.worker.ended();
    work.input.extent = NativeExtent::Whole;
    work.context.bytes = b"abcd".to_vec();
    work.input.tree.clear();
    let writer = work.input.tree.writer(4.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    for (at, &kind) in tokens.iter().enumerate() {
        let at = u32::try_from(at).expect("original file offset");
        writer.token(kind.into(), 0.into(), at.into(), (at + 1).into());
    }
    writer.leave_node(4.into());
    let _tree = writer.finished();
    work.input.grammar_kinds = TestTable::vocabulary(names.iter().map(|name| {
        CellWord::from(u64::from(u32::from(
            work.context.intern_word(name.as_bytes().into()),
        )))
    }));
    work.input.text_policy = (0..names.len())
        .map(|i| {
            if i < 2 {
                TextCarriage::Omitted
            } else {
                TextCarriage::Carries
            }
        })
        .collect();
}

fn ids(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Vec<u64> {
    match test_worker::execute(work).expect("valid kind predicate") {
        NodeTable::Materialized(table) => table
            .rows_as_words()
            .into_iter()
            .map(|row| *row.first().expect("id column"))
            .collect(),
        NodeTable::Empty => Vec::new(),
        NodeTable::Absent => panic!("Elements filter was not evaluated"),
    }
}

#[test]
fn absent_kind_cannot_hide_an_earlier_dynamic_pattern_fault() {
    check_pattern_order(
        Function::Matches,
        crate::scalar_selection::factory::new(Off),
    );
}

#[test]
fn remapped_pattern_fault_precedes_candidate_and_kind_pruning() {
    check_pattern_order(
        Function::StartsWith,
        Remap(Function::StartsWith, Function::Matches),
    );
}

fn check_pattern_order(
    function: Function,
    functions: impl ScalarSelectionServicePort + Clone + Send + Sync,
) {
    let pattern = PlanExpression::Call(FunctionCall {
        function,
        arguments: vec![column("text"), column("kind")],
    });
    let absent = compared("kind", Comparator::Equal, "absent");
    let mut work = prepared_with(
        both(pattern.clone(), absent.clone()),
        &["id"],
        functions.clone(),
    );
    let step = work.plan.as_ref()[work.node]
        .binding
        .as_ref()
        .expect("bound selection");
    let BoundOperation::Select(selection) = &step.0.data else {
        panic!("expected a selection");
    };
    assert_eq!(selection.candidates, Candidates::All);
    file(&mut work, &["", "file", "["], &[2]);
    assert_eq!(
        work.worker.file()(&mut work.input, &mut work.context).stopped(&work.plan, work.node),
        StopAnswer::Proceed
    );
    assert!(matches!(
        test_worker::execute(&mut work),
        Err(OperatorFault::InvalidPattern(detail)) if detail.pattern.as_ref() == "["
    ));

    let mut guarded = prepared_with(both(absent, pattern), &["id"], functions);
    file(&mut guarded, &["", "file", "["], &[2]);
    assert_eq!(
        guarded.worker.file()(&mut guarded.input, &mut guarded.context)
            .stopped(&guarded.plan, guarded.node),
        StopAnswer::Empty
    );
    assert_eq!(ids(&mut guarded), Vec::<u64>::new());
}

#[test]
fn kinds_succeeds() {
    let equal = |name| compared("kind", Comparator::Equal, name);
    let glob = |name| called("kind", Function::GlobAny, name);
    for (label, condition, found) in [
        (
            "prepared_masks_keep_exact_projected_rows",
            equal("word"),
            true,
        ),
        (
            "a_notequal_mask_of_file_keeps_exact_projected_rows",
            compared("kind", Comparator::NotEqual, "file"),
            true,
        ),
        (
            "a_globany_mask_of_wor_keeps_exact_projected_rows",
            glob("wor*"),
            true,
        ),
        (
            "a_notglobany_mask_of_fi_keeps_exact_projected_rows",
            not(glob("fi*")),
            true,
        ),
        (
            "a_startswith_mask_of_wo_keeps_exact_projected_rows",
            called("kind", Function::StartsWith, "wo"),
            true,
        ),
        (
            "a_endswith_mask_of_rd_keeps_exact_projected_rows",
            called("kind", Function::EndsWith, "rd"),
            true,
        ),
        (
            "a_matches_mask_of_word_keeps_exact_projected_rows",
            called("kind", Function::Matches, "^word$"),
            true,
        ),
        (
            "a_equal_mask_of_absent_keeps_exact_projected_rows",
            equal("absent"),
            false,
        ),
    ] {
        let mut work = prepared(condition, &["id", "kind", "id"]);
        file(&mut work, &["", "file", "word"], &[2]);
        let expected_kinds = [CellKind::Node, CellKind::Symbol, CellKind::Node];
        // Empty results may use the worker's distinguished Empty handle. Its shape remains in the prepared plan.
        let plan_kinds = work.plan.as_ref().nodes[0]
            .shape
            .as_ref()
            .iter()
            .map(|column| column.kind)
            .collect::<Vec<_>>();
        assert_eq!(plan_kinds, expected_kinds);
        let output = match test_worker::execute(&mut work).expect("kind predicate") {
            NodeTable::Materialized(table) => {
                let reader = table.reader();
                assert_eq!(expected_kinds, [0, 1, 2].map(|i| reader.kind(i.into())));
                table
                    .rows_as_words()
                    .into_iter()
                    .map(|row| {
                        let [start, spelling, end] = row.as_slice() else {
                            panic!("three authored columns")
                        };
                        let id = u32::try_from(*spelling).expect("source word");
                        let text: &[u8] =
                            TextBytes::from(&work.context.symbols()[id.into()]).into();
                        (*start, text.to_vec(), *end)
                    })
                    .collect::<Vec<_>>()
            }
            NodeTable::Empty => Vec::new(),
            NodeTable::Absent => panic!("missing evaluated filter"),
        };
        let expected = if found {
            vec![(1, b"word".to_vec(), 1)]
        } else {
            vec![]
        };
        crate::cases::check(ORIGIN, label, &expected, &output);
    }
}

#[test]
fn combined_kind_and_text_filters_read_the_original_elements() {
    let kind = |value| compared("kind", Comparator::Equal, value);
    let not_kind = |value| compared("kind", Comparator::NotEqual, value);
    let text = |value| compared("text", Comparator::Equal, value);
    let glob = |column, pattern| called(column, Function::GlobAny, pattern);
    let mut actual = Vec::new();
    for predicate in [
        text(""),
        compared("text", Comparator::NotEqual, ""),
        both(kind("word"), glob("text", "{a,c}")),
        glob("kind", "{file,other}"),
        not(glob("kind", "{file,other}")),
        both(glob("kind", "wo*"), not(glob("kind", "x*"))),
        kind("word"),
        both(kind("word"), text("c")),
        kind("nothing"),
        not_kind("word"),
        both(not_kind("word"), not_kind("file")),
        both(kind("word"), not_kind("file")),
    ] {
        let mut work = prepared(predicate, &["id"]);
        file(&mut work, &["", "file", "word", "other"], &[2, 3, 2]);
        actual.push(ids(&mut work));
    }
    crate::cases::check(
        ORIGIN,
        "the_elements_of_a_named_kind_are_found_among_that_kind",
        &vec![
            vec![0],
            vec![1, 2, 3],
            vec![1, 3],
            vec![0, 2],
            vec![1, 3],
            vec![1, 3],
            vec![1, 3],
            vec![3],
            vec![],
            vec![0, 2],
            vec![2],
            vec![1, 3],
        ],
        &actual,
    );
}

#[test]
fn grammar_numbers_belong_to_each_file() {
    let mut work = prepared(compared("kind", Comparator::Equal, "word"), &["id"]);
    work.input.extent = NativeExtent::Whole;
    let empty = ids(&mut work);
    let mut each = Vec::new();
    for (names, token) in [
        (&["", "file", "word"][..], 2),
        (&["", "file", "other", "word"][..], 3),
        (&["", "file", "other", "word"][..], 2),
        (&["", "file", "word"][..], 2),
    ] {
        file(&mut work, names, &[token]);
        each.push(ids(&mut work));
    }
    crate::cases::check(
        ORIGIN,
        "a_file_with_no_names_teaches_nothing_about_kinds",
        &[0, 1],
        &[empty.len(), each[0].len()],
    );
    crate::cases::check(
        ORIGIN,
        "another_language_does_not_inherit_the_sets_of_the_first",
        &vec![vec![1], vec![1], vec![], vec![1]],
        &each,
    );
}

#[test]
fn kind_name_checks_observe_only_supported_native_columns() {
    let mut recognized = Vec::new();
    for (field, test) in [
        ("kind", Comparator::Equal),
        ("text", Comparator::Equal),
        ("kind", Comparator::Less),
    ] {
        let mut work = prepared(compared(field, test, "word"), &["id"]);
        file(&mut work, &["", "file", "other"], &[2]);
        recognized.push(matches!(
            crate::file_loans::new(
                &crate::stops::factory::new(
                    crate::stops::concepts::decision::factory::new(
                        crate::run_factory::native_evaluation(&Off),
                        crate::stops::concepts::sets::factory::new(Off),
                        Off
                    ),
                    crate::run_factory::prefix(Off, &work.input.tree),
                    &Off
                ),
                work.worker.frame_owner().lend(),
                &work.input,
                &mut work.context
            )
            .stopped(&work.plan, work.node),
            StopAnswer::Empty
        ));
    }
    let mut holds = Vec::new();
    for predicate in [
        compared("kind", Comparator::Equal, "word"),
        compared("kind", Comparator::NotEqual, "word"),
        called("kind", Function::StartsWith, "wo"),
        called("kind", Function::GlobAny, "{file,word}"),
    ] {
        let mut work = prepared(predicate, &["id"]);
        file(&mut work, &["", "file", "word"], &[2]);
        holds.push(ids(&mut work).contains(&1));
    }
    crate::cases::check(
        ORIGIN,
        "a_test_on_the_name_of_a_kind_names_a_kind",
        &(vec![true, false, false], vec![true, false, true, true]),
        &(recognized, holds),
    );
}
