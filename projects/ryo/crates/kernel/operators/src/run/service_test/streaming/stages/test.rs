//! Ordered output and refusal at the actual prepare and run boundaries of each stage.
#![cfg(test)]
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PlanInput;
use crate::prepare::types::TreeForm;
use crate::prepare::types::TreeInput;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::test_streams;
use crate::test_streams::{number, relation};
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/stages/test.rs";
#[test]
fn columns_and_order() {
    let names = ["abc", "ab", "xab", "abab"];
    let calls = [
        (test_streams::capture(), vec![relation()]),
        (test_streams::equals("a", "a"), vec![test_streams::node(0)]),
        (
            test_streams::project(&["name", "b"]),
            vec![test_streams::node(1)],
        ),
        (
            test_streams::extend(vec![("n", number(7))]),
            vec![test_streams::node(2)],
        ),
    ];
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["abc", "ab", "xab", "abab", "a", "b"],
        names.map(|spelling| (spelling, 0)),
        Off,
    )
    .unwrap();
    let result = test_streams::output(&mut w, 3).unwrap();
    let rows = result
        .iter()
        .map(|row| {
            (
                test_streams::text(&mut w, row[0]),
                test_streams::text(&mut w, row[1]),
                row[2],
            )
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "a_chain_of_single_reader_stages_holds_only_its_tail",
        &[
            (b"abc".to_vec(), b"bc".to_vec(), 7),
            (b"ab".to_vec(), b"b".to_vec(), 7),
            (b"abab".to_vec(), b"bab".to_vec(), 7),
        ]
        .as_slice(),
        &rows.as_slice(),
    );
}

#[test]
fn consecutive_extensions_keep_values() {
    let names = ["abc", "ab", "xab", "abab"];
    let calls = [
        (
            test_streams::extend(vec![("first", PlanConstant::Text("a".to_owned().into()))]),
            vec![relation()],
        ),
        (
            test_streams::equals("first", "a"),
            vec![test_streams::node(0)],
        ),
        (
            test_streams::extend(vec![
                ("second", PlanConstant::Text("b".to_owned().into())),
                ("three", number(3)),
            ]),
            vec![test_streams::node(1)],
        ),
    ];
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["abc", "ab", "xab", "abab", "a", "b"],
        names.map(|spelling| (spelling, 0)),
        Off,
    )
    .unwrap();
    let result = test_streams::output(&mut w, 2).unwrap();
    let actual = result
        .iter()
        .map(|row| {
            (
                row[0],
                test_streams::text(&mut w, row[7]),
                test_streams::text(&mut w, row[8]),
                row[9],
            )
        })
        .collect::<Vec<_>>();
    let expected = (0..4)
        .map(|i| (i, b"a".to_vec(), b"b".to_vec(), 3))
        .collect();
    crate::cases::check(
        SOURCE,
        "two_extensions_in_one_chain_keep_their_own_values",
        &expected,
        &actual,
    );
}
#[test]
fn duplicates_across_original_chunks() {
    let names = ["a", "b", "ab"];
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (test_streams::between(), vec![relation()]),
            (
                test_streams::project(&["name", "between"]),
                vec![test_streams::node(0)],
            ),
        ],
        &names,
        (0..7_168).map(|i| (names[i % 3], 1)),
        Off,
    )
    .unwrap();
    let rows = test_streams::output(&mut w, 1).unwrap();
    let projected = rows
        .iter()
        .map(|row| (test_streams::text(&mut w, row[0]), row[1]))
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "a_distinct_tail_dedupes_across_chunks",
        &[(b"a".to_vec(), 1), (b"b".to_vec(), 1), (b"ab".to_vec(), 1)].as_slice(),
        &projected.as_slice(),
    );
}
#[test]
fn each_stage_runs_once() {
    let (runs, rows) = test_streams::three_stages(10_000);
    assert_eq!(rows, [vec![0, 7], vec![1, 7], vec![2, 7]]);
    crate::cases::check(SOURCE, "a_chain_calls_each_stage_once_per_chunk", &3, &runs);
}
#[test]
fn expression_refusal_on_reached_extend() {
    let names = ["abc", "ab", "xab", "abab"];
    // Both extends return WrongBinding. A successful first column in each identifies exactly
    // which kernel ran first without mistaking two equal errors for a precedence observation.
    let marker = |text: &str| PlanConstant::Text(text.to_owned().into());
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                test_streams::extend(vec![
                    ("mark", marker("upstream-mark")),
                    ("first", PlanConstant::Absent),
                ]),
                vec![relation()],
            ),
            (
                test_streams::extend(vec![
                    ("mark", marker("downstream-mark")),
                    ("out", PlanConstant::Absent),
                ]),
                vec![test_streams::node(0)],
            ),
        ],
        &names,
        names.map(|spelling| (spelling, 0)),
        Off,
    )
    .unwrap();
    assert_eq!(
        w.context.find_word(b"upstream-mark".as_slice().into()),
        TextLookup::Missing
    );
    crate::cases::check(
        SOURCE,
        "the_downstream_extension_fault_wins",
        &Err(OperatorFault::WrongBinding),
        &test_streams::output(&mut w, 1),
    );
    assert!(matches!(
        w.context.find_word(b"upstream-mark".as_slice().into()),
        TextLookup::Found(_)
    ));
    assert_eq!(
        w.context.find_word(b"downstream-mark".as_slice().into()),
        TextLookup::Missing
    );
    let mut empty = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (test_streams::equals("name", "b"), vec![relation()]),
            (
                test_streams::extend(vec![("first", PlanConstant::Absent)]),
                vec![test_streams::node(0)],
            ),
            (
                test_streams::extend(vec![("out", PlanConstant::Absent)]),
                vec![test_streams::node(1)],
            ),
        ],
        &names,
        names.map(|spelling| (spelling, 0)),
        Off,
    )
    .unwrap();
    crate::cases::check(
        SOURCE,
        "the_downstream_extension_fault_wins_over_no_rows",
        &Ok(Vec::new()),
        &test_streams::output(&mut empty, 2),
    );
    let mut invalid_span = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (test_streams::between(), vec![relation()]),
            (
                test_streams::extend(vec![("out", PlanConstant::Absent)]),
                vec![test_streams::node(0)],
            ),
        ],
        &["a"],
        (0..5_usize).map(|at| ("a", if at == 3 { (2_u64 << 32_u32) | 1 } else { 1 })),
        Off,
    )
    .unwrap();
    crate::cases::check(
        SOURCE,
        "an_extension_fault_wins_over_its_streamed_inputs",
        &Err(OperatorFault::InvalidSpan),
        &test_streams::output(&mut invalid_span, 1),
    );
}

#[test]
fn schema_admission_before_row_binding() {
    let names = ["abc", "ab", "xab", "abab"];
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                test_streams::extend(vec![("missing", PlanConstant::Absent)]),
                vec![relation()],
            ),
            (
                test_streams::project(&["kind"]),
                vec![test_streams::node(0)],
            ),
        ],
        &names,
        names.map(|spelling| (spelling, 0)),
        Off,
    )
    .unwrap();
    crate::cases::check(
        SOURCE,
        "a_stage_after_a_resolution_fault_raises_no_such_column",
        &Err(OperatorFault::WrongBinding),
        &test_streams::output(&mut w, 1),
    );
}

#[test]
fn tokens_are_split_after_the_native_tree_is_read() {
    let shape = syntax_shape();
    let tree = TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    };
    let test = test_streams::select(PlanExpression::Call(FunctionCall {
        function: Function::StartsWith,
        arguments: vec![test_streams::column("a"), test_streams::literal("0")],
    }));
    let calls = [
        (&OperatorCall::Base(0.into()), &[PlanInput::Tree(tree)][..]),
        (&test_streams::capture(), &[test_streams::node(0)][..]),
        (&test, &[test_streams::node(1)][..]),
    ];
    let mut w = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, &[])],
        Off,
    )
    .unwrap();
    w.input.extent = NativeExtent::Whole;
    w.input.grammar_kinds =
        TestTable::vocabulary(["", "file", "word", "other"].map(|kind| {
            u64::from(u32::from(w.context.intern_word(kind.as_bytes().into()))).into()
        }));
    w.input.text_policy = vec![
        crate::run::types::TextCarriage::Omitted,
        crate::run::types::TextCarriage::Omitted,
        crate::run::types::TextCarriage::Carries,
        crate::run::types::TextCarriage::Omitted,
    ];
    let writer = w.input.tree.writer(5_101.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    let mut bytes = Vec::new();
    let mut expected = Vec::new();
    for line in 0..1_700_u32 {
        let digits = format!("{line:04} ");
        bytes.extend(digits.as_bytes());
        let offset = line * 5;
        writer.enter_node(3.into(), 0.into(), offset.into());
        for (token, start) in [0_u32, 2].into_iter().enumerate() {
            let at = offset + start;
            writer.token(2.into(), 0.into(), at.into(), (at + 2).into());
            if digits.as_bytes()[2 * token] == b'0' {
                expected.push((
                    1_701 + 2 * u64::from(line) + u64::try_from(token).unwrap(),
                    vec![digits.as_bytes()[2 * token + 1]],
                ));
            }
        }
        writer.leave_node((offset + 4).into());
    }
    writer.leave_node(8_500.into());
    let _tree = writer.finished();
    w.context.bytes = bytes;
    let NodeTable::Materialized(table) = crate::test_worker::at(&mut w, 2.into()).unwrap() else {
        panic!("tree capture rows missing")
    };
    let result = table
        .rows_as_words()
        .iter()
        .map(|row| (row[0], test_streams::text(&mut w, row[6])))
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "a_text_map_head_over_the_tree_mints_between_chunks",
        &expected,
        &result,
    );
}

fn syntax_shape() -> Shape {
    Shape::from(
        [
            ("node", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("name", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    )
}
