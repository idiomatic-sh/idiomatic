//! Adversarial Round 5 regression tests for R5.11 and R5.12 in `sqlparser_tree`.

use super::adapter::empty_storage;
use super::passes::parse;
use super::types::{DecodedRange, SqlSource};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::{ByteSpan, Flag, Offset};

/// Parse `sql` into fresh `SqlStorage` and assert acceptance.
fn parse_ok(sql: &str) -> (super::types::SqlStorage, super::types::ParseMasks) {
    let mut storage = empty_storage();
    let masks = parse::parse_script(SqlSource(sql), Offset::from(0_u32), &mut storage)
        .unwrap_or_else(|err| panic!("SQL script `{sql}` must parse and lower: {err:?}"));
    (storage, masks)
}

/// Extract decoded text for a `DecodedRange` from `storage`.
fn decoded_str(storage: &super::types::SqlStorage, range: DecodedRange) -> &str {
    match range {
        DecodedRange::Absent => "",
        DecodedRange::Present { start, end } => storage
            .decoded_text
            .0
            .get(usize::try_from(start.0).unwrap_or(0)..usize::try_from(end.0).unwrap_or(0))
            .unwrap_or_default(),
    }
}

#[test]
fn r5_11_aggregate_function_argument_clauses_lower_nested_subqueries() {
    let subq_bits = syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr));
    for (sql, expected_subqueries) in [
        ("SELECT array_agg(x ORDER BY (SELECT 1)) FROM t;", 1_usize),
        (
            "SELECT array_agg(x ORDER BY a LIMIT (SELECT 1)) FROM t;",
            1_usize,
        ),
        (
            "SELECT array_agg(x WHERE (SELECT 1) = 1 ORDER BY (SELECT 2)) FROM t;",
            2_usize,
        ),
        ("SELECT any_value(x HAVING MAX (SELECT 1)) FROM t;", 1_usize),
    ] {
        let (storage, masks) = parse_ok(sql);
        let subq_count = storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count();
        assert_eq!(
            subq_count, expected_subqueries,
            "expected {expected_subqueries} SubqueryExpr nodes in `{sql}`"
        );
        assert_eq!(
            masks.absent_nodes[subq_bits],
            Flag::Lowered,
            "SubqueryExpr must not be marked absent in `{sql}`"
        );
    }
}

#[test]
fn r5_11_explain_and_other_statements_lower_children_with_real_spans() {
    let subq_bits = syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr));

    // Codex R5.11.B counterexample: EXPLAIN SELECT (SELECT 1);
    let explain_sql = "EXPLAIN SELECT (SELECT 1);";
    let (explain_storage, explain_masks) = parse_ok(explain_sql);
    let explain_stmt = explain_storage
        .nodes
        .iter()
        .find(|rec| rec.kind == Node::OtherStmt)
        .expect("EXPLAIN must allocate an OtherStmt node");
    assert_eq!(
        explain_stmt.span,
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(25_u32),
        },
        "EXPLAIN statement must have exact non-zero source span"
    );
    assert_eq!(
        explain_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::Query)
            .count(),
        2_usize,
        "EXPLAIN SELECT (SELECT 1) must lower both outer and inner Query nodes"
    );
    assert_eq!(
        explain_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count(),
        1_usize,
        "EXPLAIN SELECT (SELECT 1) must lower nested SubqueryExpr"
    );
    assert_eq!(explain_masks.absent_nodes[subq_bits], Flag::Lowered);

    // Additional non-primary statements carrying child queries/expressions.
    for (sql, expected_subqueries) in [
        ("PREPARE p AS SELECT (SELECT 1);", 1_usize),
        ("ASSERT (SELECT 1) = 1;", 1_usize),
        ("COPY (SELECT (SELECT 1)) TO 'out.csv';", 1_usize),
        ("DECLARE c CURSOR FOR SELECT (SELECT 1);", 1_usize),
        (
            "MERGE INTO t USING (SELECT (SELECT 1) AS id) s ON t.id = s.id WHEN MATCHED THEN UPDATE SET x = (SELECT 2);",
            2_usize,
        ),
        ("EXECUTE p((SELECT 1));", 1_usize),
    ] {
        let (storage, masks) = parse_ok(sql);
        let stmt_rec = storage
            .nodes
            .iter()
            .find(|rec| rec.kind == Node::OtherStmt)
            .expect("statement must produce OtherStmt");
        assert!(
            stmt_rec.span.end > stmt_rec.span.start,
            "statement `{sql}` must have non-zero span, got {:?}",
            stmt_rec.span
        );
        let subq_count = storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count();
        assert_eq!(
            subq_count, expected_subqueries,
            "expected {expected_subqueries} SubqueryExpr nodes in `{sql}`"
        );
        assert_eq!(masks.absent_nodes[subq_bits], Flag::Lowered);
    }

    // Leaf non-primary statements must also receive non-zero source spans (no BOM zero-spans).
    for leaf_sql in [
        "DROP TABLE t;",
        "DESCRIBE t;",
        "COMMIT;",
        "SELECT 1; COMMIT;",
    ] {
        let (storage, _masks) = parse_ok(leaf_sql);
        let other_stmts: Vec<_> = storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::OtherStmt)
            .collect();
        assert_eq!(
            other_stmts.len(),
            1_usize,
            "expected 1 OtherStmt in `{leaf_sql}`"
        );
        let span = other_stmts[0].span;
        assert!(
            span.end > span.start,
            "leaf statement `{leaf_sql}` must not have fabricated zero-length span: {span:?}"
        );
    }
}

#[test]
fn r5_11_deep_nested_array_data_type_lowers_formats_and_drops_on_small_stack() {
    let handle = std::thread::Builder::new()
        .name("sql-deep-array-type".to_owned())
        .stack_size(512_usize * 1024_usize)
        .spawn(|| {
            let depth = 500_usize;
            let mut sql = String::with_capacity(32_usize + depth * 2_usize);
            sql.push_str("SELECT CAST(1 AS INT");
            for _ in 0_usize..depth {
                sql.push_str("[]");
            }
            sql.push_str(");");

            let (storage, masks) = parse_ok(&sql);
            let dt_bits = syntax_types::kind_bits(Kind::Node(Node::DataType));
            assert_eq!(masks.absent_nodes[dt_bits], Flag::Lowered);
            let dt_rec = storage
                .nodes
                .iter()
                .find(|rec| rec.kind == Node::DataType)
                .expect("CAST must produce a DataType node");
            let mut expected = String::with_capacity(3_usize + depth * 2_usize);
            expected.push_str("INT");
            for _ in 0_usize..depth {
                expected.push_str("[]");
            }
            assert_eq!(decoded_str(&storage, dt_rec.name), expected);
        })
        .expect("spawn 512 KiB stack thread");
    handle
        .join()
        .expect("512 KiB deep nested array DataType thread panicked");
}

#[test]
fn r5_11_iterative_data_type_formatter_matches_sqlparser_display() {
    for (sql, expected_type) in [
        ("SELECT CAST(1 AS INT[][]);", "INT[][]"),
        ("SELECT CAST(1 AS INT[3][4]);", "INT[3][4]"),
        ("SELECT CAST(1 AS ARRAY<INT>);", "ARRAY<INT>"),
        ("SELECT CAST(1 AS ARRAY<ARRAY<INT>>);", "ARRAY<ARRAY<INT>>"),
        (
            "SELECT CAST(1 AS STRUCT<a INT, b VARCHAR>);",
            "STRUCT<a INT, b VARCHAR>",
        ),
        ("SELECT CAST(1 AS INT ARRAY[2]);", "INT ARRAY[2]"),
    ] {
        let (storage, _masks) = parse_ok(sql);
        let dt_rec = storage
            .nodes
            .iter()
            .find(|rec| rec.kind == Node::DataType)
            .expect("CAST must produce DataType");
        assert_eq!(
            decoded_str(&storage, dt_rec.name),
            expected_type,
            "formatted DataType mismatch for `{sql}`"
        );
    }
}
