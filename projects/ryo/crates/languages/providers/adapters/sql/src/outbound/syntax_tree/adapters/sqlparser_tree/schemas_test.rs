//! Schema conversion and iterative lowering/formatting tests for `sqlparser_tree`.

use super::super::passes::{parse, tree};
use super::super::types::{
    DecodedRange, LineIndex, OffsetOverflow, ParseMasks, SqlSource, SqlStorage, Utf8IndexSteps,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{ByteSpan, Flag, Offset};
use sqlparser::ast::{
    BinaryOperator, Expr, SelectItem, SetExpr, Statement, UnaryOperator, Value as SqlAstValue,
    ValueWithSpan,
};
use sqlparser::dialect::GenericDialect;
use sqlparser::keywords::Keyword;
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Location, Span, Token, Whitespace, Word as ParserWord};
use std::thread::Builder as ThreadBuilder;

#[derive(Clone, Copy)]
enum SchemaCase {
    TokensAndSpans,
    SourceLenAndBomOverflow,
    MultibyteScaling,
    AggregateArgumentClauses,
    ExplainAndOtherStatements,
    DeepNestedArrayDataType,
    AlterViewAndWindowFrames,
    CastTargetSpansAndFormatting,
}

type Input = SchemaCase;
type Value = (Kind, TokenSignificance, SqlToken, SqlToken, u32, u32, Flag);
type Failure = ();

const PASS_SENTINEL: Value = (
    Kind::Token(SqlToken::Keyword),
    TokenSignificance::Significant,
    SqlToken::Eq,
    SqlToken::Plus,
    0_u32,
    0_u32,
    Flag::Raised,
);

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("converts_sqlparser_tokens_operators_and_spans"),
        word: Word::Succeeds,
        input: || SchemaCase::TokensAndSpans,
        expect: Expect::Value((
            Kind::Extra(Extra::LineComment),
            TokenSignificance::Trivia,
            SqlToken::Neq,
            SqlToken::Minus,
            9_u32,
            13_u32,
            Flag::Raised,
        )),
    },
    Case {
        name: CaseName("rejects_unrepresentable_source_len_and_bom_overflow"),
        word: Word::Succeeds,
        input: || SchemaCase::SourceLenAndBomOverflow,
        expect: Expect::Value(PASS_SENTINEL),
    },
    Case {
        name: CaseName("multibyte_single_line_coordinate_conversion_scales_linearly"),
        word: Word::Succeeds,
        input: || SchemaCase::MultibyteScaling,
        expect: Expect::Value(PASS_SENTINEL),
    },
    Case {
        name: CaseName("aggregate_argument_clauses_lower_nested_subqueries"),
        word: Word::Succeeds,
        input: || SchemaCase::AggregateArgumentClauses,
        expect: Expect::Value(PASS_SENTINEL),
    },
    Case {
        name: CaseName("explain_and_other_statements_lower_children_with_real_spans"),
        word: Word::Succeeds,
        input: || SchemaCase::ExplainAndOtherStatements,
        expect: Expect::Value(PASS_SENTINEL),
    },
    Case {
        name: CaseName("deep_nested_array_data_type_lowers_and_drops_on_small_stack"),
        word: Word::Succeeds,
        input: || SchemaCase::DeepNestedArrayDataType,
        expect: Expect::Value(PASS_SENTINEL),
    },
    Case {
        name: CaseName("alter_view_named_window_and_frame_bounds_lower"),
        word: Word::Succeeds,
        input: || SchemaCase::AlterViewAndWindowFrames,
        expect: Expect::Value(PASS_SENTINEL),
    },
    Case {
        name: CaseName("cast_target_spans_and_iterative_data_type_formatting"),
        word: Word::Succeeds,
        input: || SchemaCase::CastTargetSpansAndFormatting,
        expect: Expect::Value(PASS_SENTINEL),
    },
];

fn parse_ok(sql: &str) -> (SqlStorage, ParseMasks) {
    let mut storage = tree::empty_storage();
    let masks = parse::parse_script(SqlSource(sql), Offset::from(0_u32), &mut storage)
        .unwrap_or_else(|err| panic!("SQL script `{sql}` must parse and lower: {err:?}"));
    (storage, masks)
}

fn decoded_str(storage: &SqlStorage, range: DecodedRange) -> &str {
    match range {
        DecodedRange::Absent => "",
        DecodedRange::Present { start, end } => storage
            .decoded_text
            .0
            .get(usize::try_from(start.0).unwrap_or(0)..usize::try_from(end.0).unwrap_or(0))
            .unwrap_or_default(),
    }
}

fn check_tokens_and_spans() -> Value {
    let comment = Token::Whitespace(Whitespace::SingleLineComment {
        comment: String::from(" hi"),
        prefix: String::from("--"),
    });
    let comment_kind = super::token_kind(&comment);
    let comment_sig = super::token_significance(&comment);
    let kw = Token::Word(ParserWord {
        value: String::from("SELECT"),
        quote_style: None,
        keyword: Keyword::SELECT,
    });
    assert_eq!(super::token_kind(&kw), Kind::Token(SqlToken::Keyword));
    assert_eq!(
        super::token_significance(&kw),
        TokenSignificance::Significant
    );
    let neq = super::binary_op_token(&BinaryOperator::NotEq);
    let minus = super::unary_op_token(UnaryOperator::Minus);
    let src = SqlSource("SELECT a\nFROM t;\n");
    let mut lines = LineIndex {
        lines: Vec::new(),
        utf8_col_bytes: Vec::new(),
        utf8_index_steps: Utf8IndexSteps(0_usize),
    };
    super::build_line_index(src, &mut lines);
    let span = super::span_to_byte_span(
        Span::new(Location::new(2, 1), Location::new(2, 5)),
        &lines,
        src,
        Offset::from(0_u32),
    );
    let leaf = super::node_is_leaf(Node::ColumnRef);
    (
        comment_kind,
        comment_sig,
        neq,
        minus,
        u32::from(span.start),
        u32::from(span.end),
        leaf,
    )
}

fn check_source_len_and_overflow() {
    let max_u32 = usize::try_from(u32::MAX).expect("64-bit usize holds u32::MAX");
    assert_eq!(
        super::validate_source_len(max_u32),
        Ok(Offset::from(u32::MAX))
    );
    if let Some(over_max) = max_u32.checked_add(1_usize) {
        assert_eq!(
            super::validate_source_len(over_max),
            Err(WalkError::Library)
        );
        assert_eq!(
            super::checked_offset(over_max, Offset::from(0_u32)),
            Err(OffsetOverflow(over_max))
        );
    }
    assert_eq!(
        super::checked_offset(max_u32 - 3_usize, Offset::from(3_u32)),
        Ok(Offset::from(u32::MAX))
    );
    assert_eq!(
        super::checked_offset(max_u32 - 2_usize, Offset::from(3_u32)),
        Err(OffsetOverflow(max_u32 - 2_usize))
    );
    assert_eq!(
        super::checked_offset(max_u32, Offset::from(1_u32)),
        Err(OffsetOverflow(max_u32))
    );
}

fn check_aggregate_argument_clauses() {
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
        assert_eq!(subq_count, expected_subqueries);
        assert_eq!(masks.absent_nodes[subq_bits], Flag::Lowered);
    }
}

fn check_explain_and_other_statements() {
    let subq_bits = syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr));
    let (explain_storage, explain_masks) = parse_ok("EXPLAIN SELECT (SELECT 1);");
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
        }
    );
    assert_eq!(
        explain_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::Query)
            .count(),
        2_usize
    );
    assert_eq!(
        explain_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count(),
        1_usize
    );
    assert_eq!(explain_masks.absent_nodes[subq_bits], Flag::Lowered);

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
        assert!(stmt_rec.span.end > stmt_rec.span.start);
        assert_eq!(
            storage
                .nodes
                .iter()
                .filter(|rec| rec.kind == Node::SubqueryExpr)
                .count(),
            expected_subqueries
        );
        assert_eq!(masks.absent_nodes[subq_bits], Flag::Lowered);
    }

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
        assert_eq!(other_stmts.len(), 1_usize);
        assert!(other_stmts[0].span.end > other_stmts[0].span.start);
    }
}

fn check_deep_nested_array_data_type() {
    let handle = ThreadBuilder::new()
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
            assert_eq!(
                masks.absent_nodes[syntax_types::kind_bits(Kind::Node(Node::DataType))],
                Flag::Lowered
            );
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
                }
            );
            assert_eq!(
                dt_rec.span,
                ByteSpan {
                    start: Offset::from(u32::try_from(expected_type_start).unwrap_or(0_u32)),
                    end: Offset::from(u32::try_from(expected_type_end).unwrap_or(0_u32)),
                }
            );
        })
        .expect("spawn 512 KiB stack thread");
    handle
        .join()
        .expect("512 KiB deep nested array DataType thread panicked");
}

fn check_alter_view_and_window_frames() {
    let subq_bits = syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr));
    let win_bits = syntax_types::kind_bits(Kind::Node(Node::WindowSpec));
    let (alter_storage, alter_masks) = parse_ok("ALTER VIEW v AS SELECT (SELECT 1);");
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
        }
    );
    assert_eq!(
        alter_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::Query)
            .count(),
        2_usize
    );
    assert_eq!(
        alter_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count(),
        1_usize
    );
    assert_eq!(alter_masks.absent_nodes[subq_bits], Flag::Lowered);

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
    assert_eq!(named_masks.absent_nodes[win_bits], Flag::Lowered);
    assert_eq!(named_masks.absent_nodes[subq_bits], Flag::Lowered);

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
            expected_subqueries
        );
        assert_eq!(masks.absent_nodes[subq_bits], Flag::Lowered);
        assert_eq!(masks.absent_nodes[win_bits], Flag::Lowered);
    }
}

fn check_cast_spans_and_formatting() {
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
            .expect("expected CastExpr");
        let dt_rec = storage
            .nodes
            .iter()
            .find(|rec| rec.kind == Node::DataType)
            .expect("expected DataType");
        assert_eq!(
            sql.get(
                usize::try_from(cast_rec.span.start.0).unwrap_or(0)
                    ..usize::try_from(cast_rec.span.end.0).unwrap_or(0)
            ),
            Some(expected_cast)
        );
        assert_eq!(
            sql.get(
                usize::try_from(dt_rec.span.start.0).unwrap_or(0)
                    ..usize::try_from(dt_rec.span.end.0).unwrap_or(0)
            ),
            Some(expected_type)
        );
    }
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
        assert_eq!(decoded_str(&storage, dt_rec.name), expected_type);
    }
}

fn measure_multibyte_single_line(count: usize) -> (usize, usize) {
    let mut src = String::with_capacity(count * 3_usize + 16_usize);
    src.push_str("SELECT ");
    for idx in 0_usize..count {
        if idx > 0_usize {
            src.push(',');
        }
        src.push('é');
    }
    let mut storage = tree::empty_storage();
    let _masks = parse::parse_script(SqlSource(&src), Offset::from(0_u32), &mut storage)
        .expect("valid multibyte SELECT list");
    let ident_bits = syntax_types::kind_bits(Kind::Token(SqlToken::Ident));
    let mut ident_count = 0_usize;
    for lex in &storage.lexemes {
        if lex.kind == ident_bits {
            let start = usize::try_from(u32::from(lex.span.start)).expect("start");
            let end = usize::try_from(u32::from(lex.span.end)).expect("end");
            assert_eq!(src.get(start..end), Some("é"));
            ident_count += 1_usize;
        }
    }
    assert_eq!(ident_count, count);
    (storage.line_index.utf8_index_steps.0, storage.lexemes.len())
}

fn check_multibyte_scaling() {
    let (steps_256, lex_256) = measure_multibyte_single_line(256_usize);
    let (steps_1024, lex_1024) = measure_multibyte_single_line(1_024_usize);
    assert!(lex_256 >= 512_usize && lex_1024 >= 2_048_usize);
    assert!(steps_256 <= 600_usize && steps_1024 <= 2_200_usize);
    assert!(steps_1024 <= steps_256 * 5_usize);
    run_deep_binary_chain_probe();
}

fn run_deep_binary_chain_probe() {
    let dialect = GenericDialect {};
    let bin_depth = 1_000_usize;
    let one = || {
        Expr::Value(ValueWithSpan {
            value: SqlAstValue::Number("1".to_owned(), false),
            span: Span::empty(),
        })
    };
    let mut chain = one();
    for _ in 0_usize..bin_depth {
        chain = Expr::BinaryOp {
            left: Box::new(chain),
            op: BinaryOperator::Plus,
            right: Box::new(one()),
        };
    }
    let mut bin_stmts = Parser::parse_sql(&dialect, "SELECT 1").expect("parse base SELECT");
    if let Some(Statement::Query(query)) = bin_stmts.first_mut()
        && let SetExpr::Select(sel) = &mut *query.body
        && let Some(SelectItem::UnnamedExpr(slot)) = sel.projection.first_mut()
    {
        *slot = chain;
    }
    let mut bin_storage = tree::empty_storage();
    let bin_present = parse::lower_and_dismantle(
        bin_stmts,
        SqlSource("SELECT 1"),
        Offset::from(0_u32),
        &mut bin_storage,
    )
    .expect("depth-1000 binary chain must lower iteratively");
    assert_eq!(
        bin_present[syntax_types::kind_bits(Kind::Node(Node::BinaryExpr))],
        Flag::Raised
    );
    assert_eq!(
        bin_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::BinaryExpr)
            .count(),
        bin_depth
    );
}

fn subject(case: Input) -> Value {
    match case {
        SchemaCase::TokensAndSpans => check_tokens_and_spans(),
        SchemaCase::SourceLenAndBomOverflow => {
            check_source_len_and_overflow();
            PASS_SENTINEL
        }
        SchemaCase::MultibyteScaling => {
            check_multibyte_scaling();
            PASS_SENTINEL
        }
        SchemaCase::AggregateArgumentClauses => {
            check_aggregate_argument_clauses();
            PASS_SENTINEL
        }
        SchemaCase::ExplainAndOtherStatements => {
            check_explain_and_other_statements();
            PASS_SENTINEL
        }
        SchemaCase::DeepNestedArrayDataType => {
            check_deep_nested_array_data_type();
            PASS_SENTINEL
        }
        SchemaCase::AlterViewAndWindowFrames => {
            check_alter_view_and_window_frames();
            PASS_SENTINEL
        }
        SchemaCase::CastTargetSpansAndFormatting => {
            check_cast_spans_and_formatting();
            PASS_SENTINEL
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
