//! End-to-end hosted relation multi-branch and Stage-1-to-Stage-2 extraction comparison tests.

use super::super as support;
use super::super::super::interface::CompareServicePort as _;
use super::super::super::schema::{EvalCell, EvalRow, ExtractedRowList, RelationSet};
use super::super::MiniProvider;
use crate::direct_match::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::FileContext;
use crate::factory as direct_factory;
use crate::walk_runner;
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::{ByteSpan, Count, FieldCode, KindBits, Offset};
use ryo_plan::compare_plan::types::CompareCellType;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, MatchQueryStage, MultiQuerySpec,
    QueryClause,
};
use ryo_plan::query_builder::schema::{
    CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
    ExtractClauseSpec, ExtractColumnSpec,
};
use ryo_plan::query_builder::types::{ContextAxis, FactComparison, FactExpr, FactProperty};
use ryo_plan::query_builder::types::{LiteralText, OrderComparison, SuppressionPolicy};

fn hosted_items_and_limits_tables() -> [RelationSet; 2] {
    [
        support::table(
            "host.items",
            &["file", "key", "group"],
            vec![
                support::row(vec![
                    support::file_cell("g1"),
                    support::text("pre_Alpha_suf"),
                    support::text("too_few"),
                ]),
                support::row(vec![
                    support::file_cell("g2a"),
                    support::text("pre_beta_suf"),
                    support::text("ok_group"),
                ]),
                support::row(vec![
                    support::file_cell("g2b"),
                    support::text("pre_gamma_suf"),
                    support::text("ok_group"),
                ]),
                support::row(vec![
                    support::file_cell("g3"),
                    support::text("pre_skip_suf"),
                    support::text("ignored"),
                ]),
            ],
        ),
        support::table(
            "host.limits",
            &["group", "min-count", "max-count"],
            vec![
                support::row(vec![
                    support::text("too_few"),
                    EvalCell::Number(2_i64),
                    EvalCell::Number(5_i64),
                ]),
                support::row(vec![
                    support::text("ok_group"),
                    EvalCell::Number(2_i64),
                    EvalCell::Number(3_i64),
                ]),
                support::row(vec![
                    support::text("ignored"),
                    EvalCell::Number(9_i64),
                    EvalCell::Number(10_i64),
                ]),
            ],
        ),
    ]
}

#[test]
fn hosted_relation_multi_branch_bounds_and_text_transforms() {
    let schemas = [
        support::rel_schema(
            "host.items",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
                ("group", CompareCellType::Text),
            ],
        ),
        support::rel_schema(
            "host.limits",
            &[
                ("group", CompareCellType::Text),
                ("min-count", CompareCellType::Number),
                ("max-count", CompareCellType::Number),
            ],
        ),
    ];
    let peer_group_eq = || {
        ComparePredSpec::eq(
            CompareValueExpr::col("peer", "group"),
            CompareValueExpr::col("lim", "group"),
        )
    };
    let mut clause = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("item", "host.items"),
            CompareBindingSpec::bind("lim", "host.limits"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::conjunction(
                ComparePredSpec::eq(
                    CompareValueExpr::col("item", "group"),
                    CompareValueExpr::col("lim", "group"),
                ),
                support::cmp_pred(
                    CompareValueExpr::col("item", "group"),
                    FactComparison::NotIn,
                    CompareValueExpr::TextSet(vec![LiteralText::from("ignored")]),
                ),
            ),
            ComparePredSpec::disjunction(
                ComparePredSpec::count(
                    CompareBindingSpec::bind("peer", "host.items"),
                    CompareDistinctSpec::AllRows,
                    peer_group_eq(),
                    OrderComparison::Less,
                    CompareValueExpr::col("lim", "min-count"),
                ),
                ComparePredSpec::count(
                    CompareBindingSpec::bind("peer", "host.items"),
                    CompareDistinctSpec::AllRows,
                    peer_group_eq(),
                    OrderComparison::Greater,
                    CompareValueExpr::col("lim", "max-count"),
                ),
            ),
        ),
        "item",
        "file",
    );
    clause.compare_fields.push(support::emit_field(
        "norm",
        CompareValueExpr::Lower(Box::new(CompareValueExpr::StripSuffix(
            Box::new(CompareValueExpr::StripPrefix(
                Box::new(CompareValueExpr::col("item", "key")),
                "pre_".into(),
            )),
            "_suf".into(),
        ))),
    ));
    clause.compare_fields.push(support::emit_field(
        "tag",
        CompareValueExpr::Concat(
            Box::new(CompareValueExpr::Concat(
                Box::new(CompareValueExpr::col("item", "group")),
                Box::new(CompareValueExpr::text(":")),
            )),
            Box::new(CompareValueExpr::Capture(
                Box::new(CompareValueExpr::Lower(Box::new(CompareValueExpr::col(
                    "item", "key",
                )))),
                "^pre_([a-z]+)".into(),
            )),
        ),
    ));
    let plan = support::plan_compare(clause, &schemas);
    let svc = support::make_compare_service();
    let prog = svc
        .compile(&[plan])
        .expect("compile hosted multi-branch rule");
    assert_eq!(
        svc.clause_count(&prog),
        Count(1_usize),
        "one compiled compare clause"
    );

    let tables = hosted_items_and_limits_tables();
    let hits = svc.execute(&prog, &tables).expect("execute hosted rule").0;
    assert_eq!(
        hits.len(),
        1_usize,
        "only out-of-bounds non-excluded group fires"
    );
    assert_eq!(hits[0].file.as_ref(), "g1", "correct file emitted");
    assert_eq!(
        hits[0].cells.as_ref(),
        &[
            (Box::from("norm"), support::text("alpha")),
            (Box::from("tag"), support::text("too_few:alpha")),
        ],
        "text transforms applied cleanly"
    );
}

fn fn_provider(src: &str) -> MiniProvider {
    let end = u32::try_from(src.len()).unwrap_or(0_u32);
    // "fn foo() { 1 }" -> name = 3..6, body = 9..14
    MiniProvider {
        nodes: vec![
            (
                NodeFacts {
                    kind: KindBits(0_u16),
                    field: FieldCode(0_u16),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0_u32),
                        end: Offset(end),
                    },
                },
                vec![1_usize],
            ),
            (
                NodeFacts {
                    kind: KindBits(1_u16),
                    field: FieldCode(0_u16),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0_u32),
                        end: Offset(end),
                    },
                },
                vec![2_usize, 3_usize],
            ),
            (
                NodeFacts {
                    kind: KindBits(2_u16),
                    field: FieldCode(1_u16),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(3_u32),
                        end: Offset(6_u32),
                    },
                },
                vec![],
            ),
            (
                NodeFacts {
                    kind: KindBits(3_u16),
                    field: FieldCode(2_u16),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(9_u32),
                        end: Offset(end),
                    },
                },
                vec![],
            ),
        ],
        directives: Vec::new(),
    }
}

#[test]
fn end_to_end_stage_one_extract_rows_feeds_stage_two_compare() {
    let mut nm = AutoAnchor::kind("ident");
    nm.auto_bind = CaptureBinding::Named("nm".into());
    let mut bd = AutoAnchor::kind("block");
    bd.auto_bind = CaptureBinding::Named("bd".into());
    let mut fn_node = AutoAnchor::kind("fn_def");
    fn_node.auto_bind = CaptureBinding::Named("fn_node".into());
    fn_node
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Field("name".into()), nm));
    fn_node
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Field("body".into()), bd));
    let extract = ExtractClauseSpec {
        clause: QueryClause::matching(fn_node),
        primary: CaptureBinding::Anonymous,
        extent: EmitExtent::Primary,
        relation: "funcs".into(),
        columns: vec![
            ExtractColumnSpec::scalar("file", FactExpr::read("fn_node", FactProperty::File)),
            ExtractColumnSpec::scalar("name", FactExpr::text_of("nm")),
            ExtractColumnSpec::scalar("body", FactExpr::text_of("bd")),
            ExtractColumnSpec::span("loc", "fn_node"),
        ],
        suppression: SuppressionPolicy::None,
    };
    let mut compare = CompareClauseSpec::clause(
        vec![
            CompareBindingSpec::bind("left", "funcs"),
            CompareBindingSpec::bind("right", "funcs"),
        ],
        ComparePredSpec::conjunction(
            ComparePredSpec::eq(
                CompareValueExpr::col("left", "body"),
                CompareValueExpr::col("right", "body"),
            ),
            support::cmp_pred(
                CompareValueExpr::col("left", "file"),
                FactComparison::Less,
                CompareValueExpr::col("right", "file"),
            ),
        ),
        "left",
        "loc",
    );
    compare.compare_fields.push(support::emit_field(
        "dup_in",
        CompareValueExpr::col("right", "file"),
    ));
    compare.compare_fields.push(support::emit_field(
        "dup_fn",
        CompareValueExpr::col("right", "name"),
    ));
    let qplan = support::plan_query(
        &MultiQuerySpec {
            match_query: MatchQueryStage::Absent,
            extracts: vec![extract],
            compares: vec![compare],
        },
        &[],
    );

    let cmp_svc = support::make_compare_service();
    let extract_prog = cmp_svc
        .compile_extract_with_capabilities(&[], support::test_caps(), &qplan.extract_plan)
        .expect("compile extract");
    let compare_prog = cmp_svc
        .compile(&[qplan.compare_plan])
        .expect("compile compare");

    let src_a = "fn foo() { 1 }";
    let src_b = "fn bar() { 1 }";
    let mut extracted = Vec::new();
    for (path, src) in [("src/a", src_a), ("src/b", src_b)] {
        let provider = fn_provider(src);
        let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
        let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
        let pass = walk_runner::concepts::walk_pass::factory::new(
            screener::factory::new(sc_eval, Off),
            token_roots::factory::new(Off),
            Off,
        );
        let runner = walk_runner::factory::new(
            pass,
            matcher::factory::new(Off),
            decision_dag::factory::new(Off),
            eval,
        crate::lexical_scope::factory::new(Off),

        crate::flat_tree_validator::factory::new(Off),
            Off,);
        let mut dm = direct_factory::new(&provider, runner, Off);
        let mut extracted_batch = ExtractedRowList(Vec::new());
        dm.extract_rows(
            &extract_prog,
            FileContext::from(path),
            ByteSlice::from(src.as_bytes()),
            &mut extracted_batch,
        )
        .expect("extract rows");
        extracted.extend(extracted_batch.0);
    }

    assert_eq!(
        cmp_svc.extract_relations(&extract_prog).len(),
        1_usize,
        "one extracted relation header"
    );
    assert_eq!(extracted.len(), 2_usize, "two extracted function rows");
    let tables = cmp_svc
        .build_relation_sets(&extract_prog, &extracted)
        .expect("build extracted tables")
        .0;
    let hits = cmp_svc
        .execute(&compare_prog, &tables)
        .expect("execute compare")
        .0;
    assert_eq!(hits.len(), 1_usize, "one cross-file duplicate body finding");
    assert_eq!(hits[0].file.as_ref(), "src/a", "emitted on earlier file");
    assert_eq!(
        hits[0].cells.as_ref(),
        &[
            (Box::from("dup_in"), support::text("src/b")),
            (Box::from("dup_fn"), support::text("bar")),
        ],
        "structured payload matches"
    );
}

#[test]
fn directed_cycles_handle_small_cycles_dags_and_thousand_node_chains() {
    let schemas = [support::rel_schema(
        "edges",
        &[
            ("file", CompareCellType::File),
            ("src", CompareCellType::Text),
            ("dst", CompareCellType::Text),
        ],
    )];
    let mut clause = CompareClauseSpec::clause(
        vec![CompareBindingSpec::bind("edge", "edges")],
        ComparePredSpec::Cyclic {
            edge_relation: "edges".into(),
            src_column: "src".into(),
            dst_column: "dst".into(),
            from_expr: CompareValueExpr::col("edge", "src"),
            to_expr: CompareValueExpr::col("edge", "dst"),
        },
        "edge",
        "file",
    );
    clause.compare_fields.push(support::emit_field(
        "from",
        CompareValueExpr::col("edge", "src"),
    ));
    clause.compare_fields.push(support::emit_field(
        "to",
        CompareValueExpr::col("edge", "dst"),
    ));
    let plan = support::plan_compare(clause, &schemas);
    let svc = support::make_compare_service();
    let prog = svc.compile(&[plan]).expect("compile cyclic rule");

    let mixed = support::table(
        "edges",
        &["file", "src", "dst"],
        vec![
            support::row(vec![
                support::file_cell("src/a"),
                support::text("a"),
                support::text("b"),
            ]),
            support::row(vec![
                support::file_cell("src/b"),
                support::text("b"),
                support::text("a"),
            ]),
            support::row(vec![
                support::file_cell("src/c"),
                support::text("c"),
                support::text("d"),
            ]),
            support::row(vec![
                support::file_cell("src/d"),
                support::text("d"),
                support::text("e"),
            ]),
            support::row(vec![
                support::file_cell("src/e"),
                support::text("e"),
                support::text("c"),
            ]),
            support::row(vec![
                support::file_cell("src/s"),
                support::text("s"),
                support::text("s"),
            ]),
            support::row(vec![
                support::file_cell("src/x"),
                support::text("x"),
                support::text("y"),
            ]),
            support::row(vec![
                support::file_cell("src/y"),
                support::text("y"),
                support::text("z"),
            ]),
        ],
    );
    let hits = svc
        .execute(&prog, &[mixed])
        .expect("execute mixed cycles")
        .0;
    let files: Vec<&str> = hits.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(
        files,
        vec!["src/a", "src/b", "src/c", "src/d", "src/e", "src/s"]
    );

    let chain_rows: Vec<EvalRow> = (0_usize..1000_usize)
        .map(|idx| {
            let from = format!("n{idx}");
            let to = format!("n{}", idx + 1_usize);
            let fname = format!("src/f{idx}");
            support::row(vec![
                support::file_cell(&fname),
                support::text(&from),
                support::text(&to),
            ])
        })
        .collect();
    let chain_hits = svc
        .execute(
            &prog,
            &[support::table(
                "edges",
                &["file", "src", "dst"],
                chain_rows.clone(),
            )],
        )
        .expect("execute 1000-node chain")
        .0;
    assert!(chain_hits.is_empty());

    let mut ring_rows = chain_rows;
    ring_rows.push(support::row(vec![
        support::file_cell("src/f1000"),
        support::text("n1000"),
        support::text("n0"),
    ]));
    let ring_hits = svc
        .execute(
            &prog,
            &[support::table("edges", &["file", "src", "dst"], ring_rows)],
        )
        .expect("execute 1001-node ring")
        .0;
    assert_eq!(ring_hits.len(), 1001_usize);
}

#[test]
fn directed_reachable_count_handles_chains_diamonds_cycles_self_loops_and_thresholds() {
    let schemas = [support::rel_schema(
        "edges",
        &[
            ("file", CompareCellType::File),
            ("src", CompareCellType::Text),
            ("dst", CompareCellType::Text),
        ],
    )];
    let build_prog = |comparison: OrderComparison, threshold: i64| {
        let mut clause = CompareClauseSpec::clause(
            vec![CompareBindingSpec::bind("edge", "edges")],
            ComparePredSpec::ReachableCount {
                edge_relation: "edges".into(),
                src_column: "src".into(),
                dst_column: "dst".into(),
                from_expr: CompareValueExpr::col("edge", "src"),
                comparison,
                rhs: CompareValueExpr::Number(threshold.into()),
            },
            "edge",
            "file",
        );
        clause.compare_fields.push(support::emit_field(
            "from",
            CompareValueExpr::col("edge", "src"),
        ));
        let plan = support::plan_compare(clause, &schemas);
        support::make_compare_service()
            .compile(&[plan])
            .expect("compile reachable_count rule")
    };
    let svc = support::make_compare_service();

    // Diamond: d0 -> d1, d0 -> d2, d1 -> d3, d2 -> d3 (d0 reaches {d1, d2, d3} = 3; d1, d2 reach 1)
    // Cycle:   c0 -> c1 -> c0                         (c0, c1 reach {c0, c1} = 2)
    // Self:    s0 -> s0                               (s0 reaches {s0} = 1)
    // Chain:   a0 -> a1 -> a2 -> a3 -> a4             (a0=4, a1=3, a2=2, a3=1)
    let graph_table = support::table(
        "edges",
        &["file", "src", "dst"],
        vec![
            support::row(vec![
                support::file_cell("f/d0a"),
                support::text("d0"),
                support::text("d1"),
            ]),
            support::row(vec![
                support::file_cell("f/d0b"),
                support::text("d0"),
                support::text("d2"),
            ]),
            support::row(vec![
                support::file_cell("f/d1"),
                support::text("d1"),
                support::text("d3"),
            ]),
            support::row(vec![
                support::file_cell("f/d2"),
                support::text("d2"),
                support::text("d3"),
            ]),
            support::row(vec![
                support::file_cell("f/c0"),
                support::text("c0"),
                support::text("c1"),
            ]),
            support::row(vec![
                support::file_cell("f/c1"),
                support::text("c1"),
                support::text("c0"),
            ]),
            support::row(vec![
                support::file_cell("f/s0"),
                support::text("s0"),
                support::text("s0"),
            ]),
            support::row(vec![
                support::file_cell("f/a0"),
                support::text("a0"),
                support::text("a1"),
            ]),
            support::row(vec![
                support::file_cell("f/a1"),
                support::text("a1"),
                support::text("a2"),
            ]),
            support::row(vec![
                support::file_cell("f/a2"),
                support::text("a2"),
                support::text("a3"),
            ]),
            support::row(vec![
                support::file_cell("f/a3"),
                support::text("a3"),
                support::text("a4"),
            ]),
        ],
    );

    let gt2 = svc
        .execute(
            &build_prog(OrderComparison::Greater, 2_i64),
            std::slice::from_ref(&graph_table),
        )
        .expect("execute reachable > 2")
        .0;
    let gt2_files: Vec<&str> = gt2.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(gt2_files, vec!["f/a0", "f/a1", "f/d0a", "f/d0b"]);

    let eq2 = svc
        .execute(
            &build_prog(OrderComparison::Equal, 2_i64),
            std::slice::from_ref(&graph_table),
        )
        .expect("execute reachable == 2")
        .0;
    let eq2_files: Vec<&str> = eq2.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(eq2_files, vec!["f/a2", "f/c0", "f/c1"]);

    let eq1 = svc
        .execute(
            &build_prog(OrderComparison::Equal, 1_i64),
            std::slice::from_ref(&graph_table),
        )
        .expect("execute reachable == 1")
        .0;
    let eq1_files: Vec<&str> = eq1.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(eq1_files, vec!["f/a3", "f/d1", "f/d2", "f/s0"]);

    let ge4 = svc
        .execute(&build_prog(OrderComparison::AtLeast, 4_i64), &[graph_table])
        .expect("execute reachable >= 4")
        .0;
    let ge4_files: Vec<&str> = ge4.iter().map(|hit| hit.file.as_ref()).collect();
    assert_eq!(ge4_files, vec!["f/a0"]);
}
