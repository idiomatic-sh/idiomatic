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
            let cast_rec = storage
                .nodes
                .iter()
                .find(|rec| rec.kind == Node::CastExpr)
                .expect("CAST must produce a CastExpr node");
            let expected_cast_start = sql.find("CAST").expect("CAST offset");
            let expected_cast_end = sql.rfind(')').expect("closing paren offset") + 1_usize;
            let expected_type_start = sql.find("INT").expect("INT offset");
            let expected_type_end = expected_cast_end - 1_usize;
            assert_eq!(
                cast_rec.span,
                ByteSpan {
                    start: Offset::from(u32::try_from(expected_cast_start).unwrap_or(0_u32)),
                    end: Offset::from(u32::try_from(expected_cast_end).unwrap_or(0_u32)),
                },
                "deeply nested array CAST must span from CAST through its structurally matched closing `)`"
            );
            assert_eq!(
                dt_rec.span,
                ByteSpan {
                    start: Offset::from(u32::try_from(expected_type_start).unwrap_or(0_u32)),
                    end: Offset::from(u32::try_from(expected_type_end).unwrap_or(0_u32)),
                },
                "deeply nested array DataType must carry exact target-type source bounds"
            );
        })
        .expect("spawn 512 KiB stack thread");
    handle
        .join()
        .expect("512 KiB deep nested array DataType thread panicked");
}

#[test]
fn r6_23_alter_view_named_window_and_window_frame_bounds_lower_and_dismantle() {
    let subq_bits = syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr));
    let win_bits = syntax_types::kind_bits(Kind::Node(Node::WindowSpec));

    // R6.23.1: ALTER VIEW v AS SELECT (SELECT 1) lowers query + nested subquery and clears absent mask.
    let alter_sql = "ALTER VIEW v AS SELECT (SELECT 1);";
    let (alter_storage, alter_masks) = parse_ok(alter_sql);
    let alter_stmt = alter_storage
        .nodes
        .iter()
        .find(|rec| rec.kind == Node::OtherStmt)
        .expect("ALTER VIEW must produce OtherStmt");
    assert_eq!(
        alter_stmt.span,
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(33_u32),
        },
        "ALTER VIEW must span from ALTER through the full query"
    );
    assert_eq!(
        alter_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::Query)
            .count(),
        2_usize,
        "ALTER VIEW AS SELECT (SELECT 1) must lower both outer and inner Query nodes"
    );
    assert_eq!(
        alter_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count(),
        1_usize,
        "ALTER VIEW AS SELECT (SELECT 1) must lower nested SubqueryExpr"
    );
    assert_eq!(alter_masks.absent_nodes[subq_bits], Flag::Lowered);

    // R6.23.2: SELECT 1 FROM t WINDOW w AS (ORDER BY (SELECT 1)) lowers named window & subquery.
    let named_win_sql = "SELECT 1 FROM t WINDOW w AS (ORDER BY (SELECT 1));";
    let (named_storage, named_masks) = parse_ok(named_win_sql);
    let win_rec = named_storage
        .nodes
        .iter()
        .find(|rec| rec.kind == Node::WindowSpec)
        .expect("WINDOW w AS (...) must produce WindowSpec");
    assert_eq!(decoded_str(&named_storage, win_rec.name), "w");
    assert_eq!(
        named_win_sql.get(
            usize::try_from(win_rec.span.start.0).unwrap_or(0)
                ..usize::try_from(win_rec.span.end.0).unwrap_or(0)
        ),
        Some("w AS (ORDER BY (SELECT 1))")
    );
    assert_eq!(
        named_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count(),
        1_usize
    );
    assert_eq!(named_masks.absent_nodes[win_bits], Flag::Lowered);
    assert_eq!(named_masks.absent_nodes[subq_bits], Flag::Lowered);

    // R6.23.3: WindowFrame boundary expressions (both OVER and named WINDOW) lower start & end bounds.
    for (sql, expected_subqueries) in [
        (
            "SELECT sum(x) OVER (ORDER BY a ROWS BETWEEN (SELECT 1) PRECEDING AND (SELECT 2) FOLLOWING) FROM t;",
            2_usize,
        ),
        (
            "SELECT sum(x) OVER (ORDER BY a RANGE (SELECT 1) PRECEDING) FROM t;",
            1_usize,
        ),
        (
            "SELECT 1 FROM t WINDOW w AS (PARTITION BY (SELECT 1) ORDER BY a ROWS BETWEEN (SELECT 2) PRECEDING AND (SELECT 3) FOLLOWING);",
            3_usize,
        ),
    ] {
        let (storage, masks) = parse_ok(sql);
        assert_eq!(
            storage
                .nodes
                .iter()
                .filter(|rec| rec.kind == Node::SubqueryExpr)
                .count(),
            expected_subqueries,
            "expected {expected_subqueries} SubqueryExpr nodes in `{sql}`"
        );
        assert_eq!(masks.absent_nodes[subq_bits], Flag::Lowered);
        assert_eq!(masks.absent_nodes[win_bits], Flag::Lowered);
    }
}

#[test]
fn r6_24_cast_nodes_carry_exact_target_type_and_cast_spans() {
    for (sql, expected_cast, expected_type) in [
        ("SELECT CAST(1 AS INT);", "CAST(1 AS INT)", "INT"),
        (
            "SELECT CAST(x AS VARCHAR(255));",
            "CAST(x AS VARCHAR(255))",
            "VARCHAR(255)",
        ),
        (
            "SELECT CAST(1 AS INT[][][]);",
            "CAST(1 AS INT[][][])",
            "INT[][][]",
        ),
        (
            "SELECT TRY_CAST(a AS ARRAY<ARRAY<INT>>);",
            "TRY_CAST(a AS ARRAY<ARRAY<INT>>)",
            "ARRAY<ARRAY<INT>>",
        ),
        ("SELECT 1::INT;", "1::INT", "INT"),
        ("SELECT x::INT[][];", "x::INT[][]", "INT[][]"),
        (
            "SELECT x::VARCHAR(64) + 1;",
            "x::VARCHAR(64)",
            "VARCHAR(64)",
        ),
    ] {
        let (storage, _masks) = parse_ok(sql);
        let cast_rec = storage
            .nodes
            .iter()
            .find(|rec| rec.kind == Node::CastExpr)
            .unwrap_or_else(|| panic!("expected CastExpr in `{sql}`"));
        let dt_rec = storage
            .nodes
            .iter()
            .find(|rec| rec.kind == Node::DataType)
            .unwrap_or_else(|| panic!("expected DataType in `{sql}`"));
        let cast_slice = sql.get(
            usize::try_from(cast_rec.span.start.0).unwrap_or(0)
                ..usize::try_from(cast_rec.span.end.0).unwrap_or(0),
        );
        let dt_slice = sql.get(
            usize::try_from(dt_rec.span.start.0).unwrap_or(0)
                ..usize::try_from(dt_rec.span.end.0).unwrap_or(0),
        );
        assert_eq!(
            cast_slice,
            Some(expected_cast),
            "CastExpr span mismatch in `{sql}`"
        );
        assert_eq!(
            dt_slice,
            Some(expected_type),
            "DataType span mismatch in `{sql}`"
        );
        assert!(
            dt_rec.span.end > dt_rec.span.start,
            "DataType span must never be zero-width in `{sql}`"
        );
    }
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
