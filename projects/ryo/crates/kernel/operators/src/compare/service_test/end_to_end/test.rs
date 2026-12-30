//! End-to-end hosted relation multi-branch and Stage-1-to-Stage-2 extraction comparison tests.

use super::super as support;
use super::super::super::interface::CompareServicePort as _;
use super::super::super::schema::{CompareCell, CompareRow, ExtractedRowList, RelationSet};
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
use ryo_plan::compare_plan::factory as plan_factory;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::ParamValue;
use ryo_plan::compare_plan::types::{CompareCellType, ParameterBindings};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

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
                    CompareCell::Number(2_i64),
                    CompareCell::Number(5_i64),
                ]),
                support::row(vec![
                    support::text("ok_group"),
                    CompareCell::Number(2_i64),
                    CompareCell::Number(3_i64),
                ]),
                support::row(vec![
                    support::text("ignored"),
                    CompareCell::Number(9_i64),
                    CompareCell::Number(10_i64),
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
    let query = r#"
        param excluded_groups: list<text>;
        compare item in "host.items", lim in "host.limits"
        where item.group = lim.group
          and item.group not in $excluded_groups
          and (count(peer in "host.items" where peer.group = lim.group) < lim."min-count"
            or count(peer in "host.items" where peer.group = lim.group) > lim."max-count");
        emit item.file (
            norm = lower(strip_suffix(strip_prefix(item.key, "pre_"), "_suf")),
            tag = concat(item.group, ":", capture(lower(item.key), "^pre_([a-z]+)"))
        );
    "#;
    let mut params = ParameterBindings::empty();
    params.0.extend([(
        WordText::from("excluded_groups"),
        ParamValue::TextList(vec![WordText::from("ignored")]),
    )]);
    let plan = support::plan_compare(query, &schemas, &params);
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
    let query = "
        match fn_node: fn_def { name: nm: ident, body: bd: block };
        extract funcs (file = fn_node.file, name = nm.text, body = bd.text, loc = fn_node.span);
        compare left in funcs, right in funcs
        where left.body = right.body and left.file < right.file;
        emit left.loc (dup_in = right.file, dup_fn = right.name);
    ";
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = plan_factory::new(
        parser,
        ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
            ryo_plan::pattern_lower::factory::new(
                ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                Off,
            ),
            Off,
        ),
        Off,
    );
    let vocab = support::sample_vocab();
    let qplan = planner
        .plan_query_with_capabilities(
            query.into(),
            &vocab,
            Count(4_usize),
            &[],
            &ParameterBindings::empty(),
            support::test_caps(),
        )
        .expect("plan end-to-end query");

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
            Off,
        );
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
    let query = "
        compare edge in edges
        where cyclic(edges, src, dst, edge.src, edge.dst);
        emit edge.file (from = edge.src, to = edge.dst);
    ";
    let plan = support::plan_compare(query, &schemas, &ParameterBindings::empty());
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

    let chain_rows: Vec<CompareRow> = (0_usize..1000_usize)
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
