//! The original capture graph, expanding rows and two competing row faults.
#![cfg(test)]
use crate::test_streams::{
    capture, column, equals, faulting, file, literal, node, output, project, relation, select, text,
};
use crate::{ExpressionPair, Function, FunctionCall, OperatorFault, PlanExpression};
use instrumentation::Off;
const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/test.rs";

#[test]
fn capture_reader() {
    let names = ["abc", "ab", "xab", "abab", "a"];
    let calls = [
        (capture(), vec![relation()]),
        (equals("a", "a"), vec![node(0)]),
        (project(&["name", "b"]), vec![node(1)]),
    ];
    let mut w = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &calls,
        &names,
        names[..4].iter().map(|spelling| (*spelling, 0)),
        Off,
    )
    .unwrap();
    let kept = output(&mut w, 1).unwrap();
    let original: Vec<_> = kept.iter().map(|row| row[0]).collect();
    crate::cases::check(
        SOURCE,
        "a_capture_read_by_one_filter_holds_no_rows",
        &[0, 1, 3].as_slice(),
        &original.as_slice(),
    );
    let result = output(&mut w, 2).unwrap();
    let projected = result
        .iter()
        .map(|row| (text(&mut w, row[0]), text(&mut w, row[1])))
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "a_node_the_engine_ran_first_starts_the_chain",
        &[
            (b"abc".to_vec(), b"bc".to_vec()),
            (b"ab".to_vec(), b"b".to_vec()),
            (b"abab".to_vec(), b"bab".to_vec()),
        ]
        .as_slice(),
        &projected.as_slice(),
    );
}

#[test]
fn names_minted_across_rows() {
    let names = (0..40_usize)
        .map(|at| format!("{at:02}{}", "ab".repeat(50)))
        .collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let predicate = |function, col, word| {
        PlanExpression::Call(FunctionCall {
            function,
            arguments: vec![column(col), literal(word)],
        })
    };
    let select = select(PlanExpression::And(ExpressionPair {
        left: Box::new(predicate(Function::StartsWith, "a", "0")),
        right: Box::new(predicate(Function::EndsWith, "b", "b")),
    }));
    let mut w = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(capture(), vec![relation()]), (select, vec![node(0)])],
        &names,
        names.iter().map(|spelling| (*spelling, 0)),
        Off,
    )
    .unwrap();
    let actual = output(&mut w, 1)
        .unwrap()
        .into_iter()
        .map(|row| (row[0], text(&mut w, row[7]), text(&mut w, row[8])))
        .collect::<Vec<_>>();
    let expected = names
        .iter()
        .enumerate()
        .filter(|(_, word)| word.starts_with('0'))
        .flat_map(|(at, name)| {
            (1..name.len()).map(move |end| {
                (
                    u64::try_from(at).unwrap(),
                    name.as_bytes()[..end].to_vec(),
                    name.as_bytes()[end..].to_vec(),
                )
            })
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "a_filter_after_a_capture_reads_the_names_it_minted",
        &expected,
        &actual,
    );
}
#[test]
fn expanding_capture() {
    let name = "x".repeat(2_001);
    let calls = [
        (capture(), vec![relation()]),
        (equals("a", "x"), vec![node(0)]),
    ];
    let mut w = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &calls,
        &[&name, "x"],
        std::iter::repeat_n((name.as_str(), 0), 200),
        Off,
    )
    .unwrap();
    let result = output(&mut w, 1).unwrap();
    let expected: Vec<u64> = (0..200).collect();
    crate::cases::check(
        SOURCE,
        "a_capture_that_expands_rows_keeps_chunks_within_the_cell_bound",
        &expected,
        &result.iter().map(|row| row[0]).collect(),
    );
    assert_eq!(text(&mut w, result[0][7]), b"x");
    assert_eq!(text(&mut w, result[0][8]), name.as_bytes()[1..]);
}
#[test]
fn competing_faults() {
    for (label, span_fault, pattern_fault) in [
        ("the_earliest_rows_fault_wins_across_chunks", 5_120, 1_536),
        (
            "the_earliest_rows_fault_wins_across_chunks_the_map_first",
            1_536,
            5_120,
        ),
    ] {
        crate::test_streams::check_pattern_site(7_168, pattern_fault);
        let mut w = faulting(7_168, span_fault, pattern_fault);
        crate::cases::check(
            SOURCE,
            label,
            &Err(OperatorFault::InvalidSpan),
            &output(&mut w, 1),
        );
    }
}

#[test]
fn fanout_of_one_left_row() {
    let calls = [
        (equals("name", "y"), vec![relation()]),
        (
            crate::test_streams::join(
                "file",
                "file",
                &[("left", "l", "node"), ("right", "r", "node")],
            ),
            vec![node(0), relation()],
        ),
        (
            crate::test_streams::extend(vec![("one", crate::test_streams::number(1))]),
            vec![node(1)],
        ),
    ];
    let mut w = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &calls,
        &["x", "y"],
        std::iter::repeat_n(("x", 1), 20_000).chain([("y", 1)]),
        Off,
    )
    .unwrap();
    let rows = output(&mut w, 2).unwrap();
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.as_slice(), [20_000, u64::try_from(i).unwrap(), 1]);
    }
    crate::cases::check(
        SOURCE,
        "one_left_rows_answers_are_handed_on_in_one_chunk",
        &20_001,
        &rows.len(),
    );
}

/// A complete-width declaration and a one-column-short physical table, exactly as the old lender produced.
fn declared(
    kinds: &[(&str, ryo_table::table::types::CellKind)],
) -> ryo_table::table::schema::Shape {
    ryo_table::table::schema::Shape::from(
        kinds
            .iter()
            .map(|&(name, kind)| ryo_table::table::types::ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}
fn defines_shape() -> ryo_table::table::schema::Shape {
    use ryo_table::table::types::CellKind::{File, Node, Span, Symbol};
    declared(&[
        ("id", Node),
        ("kind", Symbol),
        ("refinement", Symbol),
        ("name", Symbol),
        ("owner", Node),
        ("file", File),
        ("span", Span),
    ])
}
fn short(shape: &ryo_table::table::schema::Shape) -> crate::test_tables::TestTable {
    let columns = shape.as_ref();
    let narrow = ryo_table::table::schema::Shape::from(columns[..columns.len() - 1].to_vec());
    crate::test_tables::TestTable::from_rows(&narrow, &[&vec![0; columns.len() - 1]])
}
#[test]
fn short_projection_head() {
    let shape = defines_shape();
    let mut w = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project(&["id"]),
        [relation()],
        std::slice::from_ref(&shape),
        vec![short(&shape)],
        Off,
    )
    .unwrap();
    crate::cases::check(
        SOURCE,
        "a_short_view_read_as_a_chains_head_is_refused",
        &Err(OperatorFault::ShapeMismatch),
        &output(&mut w, 0),
    );
    assert!(matches!(
        crate::run::service::rows(&w.worker, 0.into()),
        crate::NodeRows::Absent
    ));
}
#[test]
fn short_probe_right() {
    use ryo_table::table::types::CellKind::{File, Flag, Node, Span, Symbol};
    let defines = defines_shape();
    let comment = declared(&[
        ("id", Node),
        ("text", Symbol),
        ("file", File),
        ("span", Span),
        ("doc", Flag),
    ]);
    let source = crate::test_tables::TestTable::from_rows(&defines, &[&[0, 0, 0, 0, 0, 0, 1]]);
    let incomplete = short(&comment);
    let right = crate::PlanInput::Relation(1.into());
    let mut w = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&crate::run::service_test::all_selected(), &[relation()]),
            (
                &crate::test_streams::join("id", "id", &[("id", "l", "id")]),
                &[node(0), right],
            ),
        ],
        &[defines, comment],
        vec![source, incomplete],
        Off,
    )
    .unwrap();
    crate::cases::check(
        SOURCE,
        "a_short_view_read_as_a_probes_right_is_refused",
        &Err(OperatorFault::ShapeMismatch),
        &output(&mut w, 1),
    );
    assert!(matches!(
        crate::run::service::rows(&w.worker, 1.into()),
        crate::NodeRows::Absent
    ));
}
