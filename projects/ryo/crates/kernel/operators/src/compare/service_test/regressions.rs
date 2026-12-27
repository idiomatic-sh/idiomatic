//! Round-2 adversarial regression tests covering R2-P0-09 through R2-P0-16 and R2-P1-10.

mod round3_cancellation;

use super::super::errors::{CompareCompileError, CompareExecError};
use super::super::factory as compare_factory;
use super::super::interface::CompareServicePort as _;
use super::super::schema::{CompareCell, CompareRow};
use super::super::service::exec::execute_program_with_stats;
use super::{file_cell, plan_compare, rel_schema, row, sample_vocab, span_cell, table, text};
use instrumentation::Off;
use ryo_language::{Count, KindBits};
use ryo_plan::compare_plan::errors::ComparePlanError;
use ryo_plan::compare_plan::factory as plan_factory;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareExpr, ComparePlan, ComparePredicate, ExtractClause,
    ExtractColumnPlan, ExtractExpr, ExtractPlan, ParameterBindings, RelationColumnSchema,
    RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, MatchClause, MatchElement, MatchExtent, MatchValue,
    StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

fn make_two_binding_plan(predicate: ComparePredicate) -> ComparePlan {
    ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![
                CompareBindingPlan {
                    alias: WordText::from("left"),
                    relation: WordText::from("rel_a"),
                },
                CompareBindingPlan {
                    alias: WordText::from("right"),
                    relation: WordText::from("rel_b"),
                },
            ],
            predicate,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::File,
            }),
            fields: Vec::new(),
        }],
    }
}

/// R2-P0-11: planner and operator compiler both reject disconnected and cancelling Cartesian joins.
#[test]
fn rejects_unbounded_and_cancelling_cartesian_joins_at_plan_and_compile_time() {
    let schemas = [
        rel_schema(
            "rel_a",
            &[
                ("file", CompareCellType::File),
                ("val", CompareCellType::Number),
            ],
        ),
        rel_schema(
            "rel_b",
            &[
                ("file", CompareCellType::File),
                ("val", CompareCellType::Number),
            ],
        ),
    ];
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = plan_factory::new(parser, Off);
    let vocab = sample_vocab();
    let svc = compare_factory::new(Off);
    let empty = ParameterBindings::empty();

    for query in [
        "compare left in rel_a, right in rel_b where left.val < right.val; emit left;",
        "compare left in rel_a, right in rel_b; emit left;",
        "compare left in rel_a, right in rel_b where left.val - left.val = right.val - right.val; emit left;",
        "compare left in rel_a where not exists (right in rel_b where right.val > left.val); emit left;",
        "compare left in rel_a where count(right in rel_b where right.val > left.val) > 0; emit left;",
    ] {
        assert_eq!(
            planner.plan_query_with_capabilities(
                query.into(),
                &vocab,
                Count(4_usize),
                &schemas,
                &empty,
                super::test_caps(),
            ),
            Err(ComparePlanError::UnboundedJoin),
            "planner rejects unbounded join: {query}"
        );
    }

    let a_val = CompareExpr::Column(CompareColumnRef {
        binding: Count(0_usize),
        column: Count(1_usize),
        cell_type: CompareCellType::Number,
    });
    let b_val = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count(1_usize),
        cell_type: CompareCellType::Number,
    });

    assert_eq!(
        svc.compile(&[make_two_binding_plan(ComparePredicate::Compare(
            CompareComparison {
                left: a_val.clone(),
                comparison: Comparison::Less,
                right: b_val.clone(),
            }
        ))])
        .unwrap_err(),
        CompareCompileError::UnboundedJoin,
        "compiler rejects non-equi multi-relation join"
    );
    assert_eq!(
        svc.compile(&[make_two_binding_plan(ComparePredicate::Compare(
            CompareComparison {
                left: CompareExpr::Subtract(Box::new(a_val.clone()), Box::new(a_val.clone())),
                comparison: Comparison::Equal,
                right: CompareExpr::Subtract(Box::new(b_val.clone()), Box::new(b_val.clone())),
            }
        ))])
        .unwrap_err(),
        CompareCompileError::UnboundedJoin,
        "compiler rejects a.val - a.val = b.val - b.val"
    );
    assert_eq!(
        svc.compile(&[make_two_binding_plan(ComparePredicate::Compare(
            CompareComparison {
                left: CompareExpr::Subtract(
                    Box::new(CompareExpr::Add(
                        Box::new(a_val.clone()),
                        Box::new(CompareExpr::Number(Integer::from(1_i64))),
                    )),
                    Box::new(a_val),
                ),
                comparison: Comparison::Equal,
                right: CompareExpr::Subtract(
                    Box::new(CompareExpr::Add(
                        Box::new(b_val.clone()),
                        Box::new(CompareExpr::Number(Integer::from(1_i64))),
                    )),
                    Box::new(b_val),
                ),
            }
        ))])
        .unwrap_err(),
        CompareCompileError::UnboundedJoin,
        "compiler rejects (a.val + 1) - a.val = (b.val + 1) - b.val"
    );
}

/// R2-P0-10: `or` with two `count(...)` subqueries MUST build each index ONCE (never per row).
#[test]
fn hoisted_or_subqueries_build_indexes_once_and_scale_linearly() {
    let schemas = [
        rel_schema(
            "host.items",
            &[
                ("file", CompareCellType::File),
                ("group", CompareCellType::Text),
            ],
        ),
        rel_schema(
            "host.limits",
            &[
                ("group", CompareCellType::Text),
                ("min-count", CompareCellType::Number),
                ("max-count", CompareCellType::Number),
            ],
        ),
    ];
    let query = r#"
        compare lim in "host.limits"
        where (count(peer in "host.items" where peer.group = lim.group) < lim."min-count"
            or count(peer in "host.items" where peer.group = lim.group) > lim."max-count");
        emit lim.group;
    "#;
    let plan = plan_compare(query, &schemas, &ParameterBindings::empty());
    let svc = compare_factory::new(Off);
    let prog = svc
        .compile(&[plan])
        .expect("compile hoisted OR count query");

    let n = 5_000_usize;
    let item_rows: Vec<CompareRow> = (0_usize..n)
        .map(|idx| {
            let file = format!("f{idx}.rs");
            let grp = format!("g{idx}");
            row(vec![file_cell(&file), text(&grp)])
        })
        .collect();
    let limit_rows: Vec<CompareRow> = (0_usize..n)
        .map(|idx| {
            let grp = format!("g{idx}");
            // Group 0 violates min-count (1 < 2); all others are within [1, 1].
            let min_c = if idx == 0_usize { 2_i64 } else { 1_i64 };
            row(vec![
                text(&grp),
                CompareCell::Number(min_c),
                CompareCell::Number(1_i64),
            ])
        })
        .collect();
    let tables = [
        table("host.items", &["file", "group"], item_rows),
        table(
            "host.limits",
            &["group", "min-count", "max-count"],
            limit_rows,
        ),
    ];

    let (hits, stats) =
        execute_program_with_stats(&prog, &tables).expect("execute 5000x5000 hoisted OR query");
    assert_eq!(
        stats.subquery_builds, 2_usize,
        "each count(...) inside OR built exactly ONCE (never 2 * 5000)"
    );
    assert_eq!(hits.len(), 1_usize, "only group g0 violates min-count");
    assert_eq!(hits[0].file.as_ref(), "g0", "correct violating group");
}

/// R2-P0-11: unreferenced right-hand binding collapses to a deduplicated semi-join.
#[test]
fn unreferenced_right_binding_executes_as_deduplicated_semi_join() {
    let schemas = [
        rel_schema(
            "left_rows",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
            ],
        ),
        rel_schema("right_rows", &[("key", CompareCellType::Text)]),
    ];
    let query = "
        compare a in left_rows, b in right_rows
        where a.key = b.key;
        emit a.file;
    ";
    let plan = plan_compare(query, &schemas, &ParameterBindings::empty());
    let svc = compare_factory::new(Off);
    let prog = svc.compile(&[plan]).expect("compile semi-join query");

    let n = 1_500_usize;
    let left_data: Vec<CompareRow> = (0_usize..n)
        .map(|idx| {
            let fname = format!("f{idx:04}.rs");
            row(vec![file_cell(&fname), text("same_key")])
        })
        .collect();
    let right_data: Vec<CompareRow> = vec![row(vec![text("same_key")]); n];
    let tables = [
        table("left_rows", &["file", "key"], left_data),
        table("right_rows", &["key"], right_data),
    ];
    let hits = svc.execute(&prog, &tables).expect("execute semi-join");
    assert_eq!(
        hits.len(),
        n,
        "all 1500 left rows emitted without 2.25M pair blowup"
    );
}

fn cyclic_subquery_fixture() -> (
    [RelationSchema; 2],
    [super::super::schema::RelationTable; 2],
) {
    let schemas = [
        rel_schema(
            "nodes",
            &[
                ("file", CompareCellType::File),
                ("id", CompareCellType::Text),
            ],
        ),
        rel_schema(
            "edges",
            &[
                ("src", CompareCellType::Text),
                ("dst", CompareCellType::Text),
            ],
        ),
    ];
    let tables = [
        table(
            "nodes",
            &["file", "id"],
            vec![
                row(vec![file_cell("loop.rs"), text("s")]),
                row(vec![file_cell("dag.rs"), text("x")]),
            ],
        ),
        table(
            "edges",
            &["src", "dst"],
            vec![
                row(vec![text("s"), text("s")]),
                row(vec![text("x"), text("y")]),
            ],
        ),
    ];
    (schemas, tables)
}

/// R2-P0-12: `cyclic(...)` inside `exists`, `not exists`, and `count` is clause-order independent.
#[test]
fn nested_cyclic_in_subqueries_is_independent_of_clause_order() {
    let (schemas, tables) = cyclic_subquery_fixture();
    let empty = ParameterBindings::empty();
    let q_exists = "
        compare n in nodes
        where exists (e in edges where e.src = n.id and cyclic(edges, src, dst, e.src, e.dst));
        emit n.file;
    ";
    let q_not_exists = "
        compare n in nodes
        where not exists (e in edges where e.src = n.id and cyclic(edges, src, dst, e.src, e.dst));
        emit n.file;
    ";
    let q_count = "
        compare n in nodes
        where count(e in edges where e.src = n.id and cyclic(edges, src, dst, e.src, e.dst)) > 0;
        emit n.file;
    ";
    let q_direct = "
        compare e in edges
        where cyclic(edges, src, dst, e.src, e.dst);
        emit e.src;
    ";
    let svc = compare_factory::new(Off);

    // Order A: subquery clause executes FIRST (alone) — SCC must already be prepared!
    let prog_first = svc
        .compile(&[plan_compare(q_exists, &schemas, &empty)])
        .expect("compile exists-cyclic alone");
    let hits_first = svc
        .execute(&prog_first, &tables)
        .expect("execute exists-cyclic alone");
    let files_first: Vec<&str> = hits_first.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files_first,
        vec!["loop.rs"],
        "self-loop detected when clause is first"
    );

    // Order B: preceded by an unrelated direct cyclic clause — results MUST be identical!
    let prog_second = svc
        .compile(&[
            plan_compare(q_direct, &schemas, &empty),
            plan_compare(q_exists, &schemas, &empty),
        ])
        .expect("compile direct + exists-cyclic");
    let hits_second = svc
        .execute(&prog_second, &tables)
        .expect("execute direct + exists-cyclic");
    let files_second: Vec<&str> = hits_second
        .iter()
        .filter(|hit| hit.rule.0 == 1_usize)
        .map(|hit| hit.file.as_ref())
        .collect();
    assert_eq!(
        files_first, files_second,
        "exists(cyclic) result identical regardless of clause order"
    );

    // `not exists` containing `cyclic` executing first: only DAG node survives.
    let prog_ne = svc
        .compile(&[plan_compare(q_not_exists, &schemas, &empty)])
        .expect("compile not-exists-cyclic");
    let hits_ne = svc
        .execute(&prog_ne, &tables)
        .expect("execute not-exists-cyclic");
    let files_ne: Vec<&str> = hits_ne.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files_ne,
        vec!["dag.rs"],
        "not-exists(cyclic) keeps only acyclic node"
    );

    // `count` containing `cyclic` executing first: only self-loop node has count > 0.
    let prog_cnt = svc
        .compile(&[plan_compare(q_count, &schemas, &empty)])
        .expect("compile count-cyclic");
    let hits_cnt = svc
        .execute(&prog_cnt, &tables)
        .expect("execute count-cyclic");
    let files_cnt: Vec<&str> = hits_cnt.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files_cnt,
        vec!["loop.rs"],
        "count(cyclic) detects self-loop when first"
    );
}

/// R2-P0-13: reject missing relations, duplicate relations, and wrong anchor cell types.
#[test]
fn rejects_missing_duplicate_relations_and_wrong_anchor_types() {
    let schemas = [
        rel_schema(
            "exports",
            &[
                ("file", CompareCellType::File),
                ("sym", CompareCellType::Text),
            ],
        ),
        rel_schema(
            "imports",
            &[
                ("file", CompareCellType::File),
                ("sym", CompareCellType::Text),
            ],
        ),
        rel_schema("spans", &[("loc", CompareCellType::Span)]),
    ];
    let svc = compare_factory::new(Off);
    let empty = ParameterBindings::empty();

    let q_anti = "
        compare exp in exports
        where not exists (imp in imports where imp.sym = exp.sym);
        emit exp.file;
    ";
    let prog_anti = svc
        .compile(&[plan_compare(q_anti, &schemas, &empty)])
        .expect("compile antijoin");
    let only_exports = [table(
        "exports",
        &["file", "sym"],
        vec![row(vec![file_cell("a.rs"), text("fn_a")])],
    )];
    assert_eq!(
        svc.execute(&prog_anti, &only_exports),
        Err(CompareExecError::MissingRelation),
        "omitted relation rejected loudly"
    );

    let dup_tables = [
        table("exports", &["file", "sym"], Vec::new()),
        table("exports", &["file", "sym"], Vec::new()),
        table("imports", &["file", "sym"], Vec::new()),
    ];
    assert_eq!(
        svc.execute(&prog_anti, &dup_tables),
        Err(CompareExecError::DuplicateRelation),
        "duplicate relation table rejected loudly"
    );

    let q_span = "compare s in spans; emit s.loc;";
    let prog_span = svc
        .compile(&[plan_compare(q_span, &schemas, &empty)])
        .expect("compile span anchor");
    let bad_span_table = [table("spans", &["loc"], vec![row(vec![file_cell("a.rs")])])];
    assert_eq!(
        svc.execute(&prog_span, &bad_span_table),
        Err(CompareExecError::InvalidAnchorCell),
        "file cell cannot silently satisfy a SpanColumn anchor"
    );

    let q_file = "compare e in exports; emit e.file;";
    let prog_file = svc
        .compile(&[plan_compare(q_file, &schemas, &empty)])
        .expect("compile file anchor");
    let bad_file_table = [table(
        "exports",
        &["file", "sym"],
        vec![row(vec![span_cell("a.rs", 0_u32, 4_u32), text("x")])],
    )];
    assert_eq!(
        svc.execute(&prog_file, &bad_file_table),
        Err(CompareExecError::InvalidAnchorCell),
        "span cell cannot silently satisfy a FileColumn anchor"
    );
}

/// R2-P0-13: reject unknown extract relation references and reserved `files` extraction targets.
#[test]
fn rejects_unknown_and_reserved_extract_relations() {
    let svc = compare_factory::new(Off);
    let dummy_matcher = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits(1_u16)],
            tests: Vec::new(),
            line_spatial: ryo_plan::pattern_plan::types::LineSpatialFilter::Any,
            capture: CaptureMode::Project,
            edges: Vec::new(),
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let bad_extract = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: dummy_matcher.clone(),
            relation: WordText::from("ghost_rel"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Bytes(WordText::from("v"))),
            }],
        }],
        schemas: vec![RelationSchema {
            name: WordText::from("real_rel"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
            }],
        }],
    };
    assert_eq!(
        svc.compile_extract_with_capabilities(&[], super::test_caps(), &bad_extract)
            .unwrap_err(),
        CompareCompileError::UnknownRelation,
        "unknown extract relation rejected loudly"
    );

    let files_extract = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: dummy_matcher,
            relation: WordText::from("files"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Bytes(WordText::from("v"))),
            }],
        }],
        schemas: vec![RelationSchema {
            name: WordText::from("files"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("c"),
                cell_type: CompareCellType::Text,
            }],
        }],
    };
    assert_eq!(
        svc.compile_extract_with_capabilities(&[], super::test_caps(), &files_extract)
            .unwrap_err(),
        CompareCompileError::ReservedRelation,
        "reserved files relation rejected in compile_extract"
    );
}

fn tuple_ordering_table() -> [super::super::schema::RelationTable; 1] {
    [table(
        "pairs",
        &["file", "a", "b", "name"],
        vec![
            row(vec![
                file_cell("0_9.rs"),
                CompareCell::Number(0),
                CompareCell::Number(9),
                text("a"),
            ]),
            row(vec![
                file_cell("1_0.rs"),
                CompareCell::Number(1),
                CompareCell::Number(0),
                text("b"),
            ]),
            row(vec![
                file_cell("1_1.rs"),
                CompareCell::Number(1),
                CompareCell::Number(1),
                text("c"),
            ]),
            row(vec![
                file_cell("1_2.rs"),
                CompareCell::Number(1),
                CompareCell::Number(2),
                text("d"),
            ]),
            row(vec![
                file_cell("2_0.rs"),
                CompareCell::Number(2),
                CompareCell::Number(0),
                text("e"),
            ]),
        ],
    )]
}

/// R2-P0-16: lexicographic tuple `<`/`<=`/`>`/`>=`, empty glob list, and explicit `CompareCell::Absent`.
#[test]
fn tuple_ordering_empty_glob_list_and_absent_values_match_semantics() {
    let schemas = [rel_schema(
        "pairs",
        &[
            ("file", CompareCellType::File),
            ("a", CompareCellType::Number),
            ("b", CompareCellType::Number),
            ("name", CompareCellType::Text),
        ],
    )];
    let svc = compare_factory::new(Off);
    let empty = ParameterBindings::empty();

    // Lexicographic tuple comparisons: `(2, 0) < (1, 0)` MUST be FALSE; `(1, 0) <= (1, 0)` MUST be TRUE!
    let query_less = "compare p in pairs where (p.a, p.b) < (1, 1); emit p.file;";
    let query_at_most = "compare p in pairs where (p.a, p.b) <= (1, 0); emit p.file;";
    let query_greater = "compare p in pairs where (p.a, p.b) > (1, 1); emit p.file;";
    let query_at_least = "compare p in pairs where (p.a, p.b) >= (1, 1); emit p.file;";
    let prog_tup = svc
        .compile(&[
            plan_compare(query_less, &schemas, &empty),
            plan_compare(query_at_most, &schemas, &empty),
            plan_compare(query_greater, &schemas, &empty),
            plan_compare(query_at_least, &schemas, &empty),
        ])
        .expect("compile tuple comparisons");
    let tbl = tuple_ordering_table();
    let hits = svc
        .execute(&prog_tup, &tbl)
        .expect("execute tuple comparisons");
    let by_rule = |ord: usize| -> Vec<&str> {
        hits.iter()
            .filter(|hit| hit.rule.0 == ord)
            .map(|hit| hit.file.as_ref())
            .collect()
    };
    assert_eq!(
        by_rule(0),
        vec!["0_9.rs", "1_0.rs"],
        "(a,b) < (1,1) lexicographic"
    );
    assert_eq!(
        by_rule(1),
        vec!["0_9.rs", "1_0.rs"],
        "(a,b) <= (1,0) includes equal tuple"
    );
    assert_eq!(
        by_rule(2),
        vec!["1_2.rs", "2_0.rs"],
        "(a,b) > (1,1) lexicographic"
    );
    assert_eq!(
        by_rule(3),
        vec!["1_1.rs", "1_2.rs", "2_0.rs"],
        "(a,b) >= (1,1) includes equal"
    );

    // Empty glob list: positive `glob` matches NOTHING; `not glob` matches ALL rows!
    let mut empty_globs = ParameterBindings::empty();
    empty_globs.bind_text_list("globs", &[]);
    let q_glob =
        "param globs: list<text>; compare p in pairs where p.file glob $globs; emit p.file;";
    let q_not_glob =
        "param globs: list<text>; compare p in pairs where p.file not glob $globs; emit p.file;";
    let prog_glob = svc
        .compile(&[
            plan_compare(q_glob, &schemas, &empty_globs),
            plan_compare(q_not_glob, &schemas, &empty_globs),
        ])
        .expect("compile empty glob list");
    let glob_hits = svc
        .execute(&prog_glob, &tbl)
        .expect("execute empty glob list");
    assert_eq!(
        glob_hits.iter().filter(|hit| hit.rule.0 == 0).count(),
        0_usize,
        "empty glob list matches NOTHING"
    );
    assert_eq!(
        glob_hits.iter().filter(|hit| hit.rule.0 == 1).count(),
        5_usize,
        "not glob empty list matches all rows"
    );

    // Absent emit value: failed `strip_prefix` emits `CompareCell::Absent` (NEVER empty string!).
    let q_absent = "
        compare p in pairs where p.a = 1 and p.b = 0;
        emit p.file (stripped = strip_prefix(p.name, \"missing_\"));
    ";
    let prog_absent = svc
        .compile(&[plan_compare(q_absent, &schemas, &empty)])
        .expect("compile absent emit");
    let absent_hits = svc
        .execute(&prog_absent, &tbl)
        .expect("execute absent emit");
    assert_eq!(absent_hits.len(), 1_usize, "one matching row");
    assert_eq!(
        absent_hits[0].cells.as_ref(),
        &[(Box::from("stripped"), CompareCell::Absent)],
        "missing expression emits CompareCell::Absent, never empty Text"
    );
}
