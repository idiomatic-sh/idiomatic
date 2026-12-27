//! End-to-end hosted relation multi-branch and Stage-1-to-Stage-2 extraction comparison tests.

use super::super::factory as compare_factory;
use super::super::interface::CompareServicePort as _;
use super::super::schema::CompareCell;
use super::{MiniProvider, file_cell, plan_compare, rel_schema, row, sample_vocab, table, text};
use crate::direct_match::concepts::{
    evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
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
use ryo_plan::compare_plan::types::{CompareCellType, ParameterBindings};
use ryo_ryoql::pattern::types::PatternLibrary;

fn hosted_items_and_limits_tables() -> [super::super::schema::RelationTable; 2] {
    [
        table(
            "host.items",
            &["file", "key", "group"],
            vec![
                row(vec![
                    file_cell("g1.rs"),
                    text("pre_Alpha_suf"),
                    text("too_few"),
                ]),
                row(vec![
                    file_cell("g2a.rs"),
                    text("pre_beta_suf"),
                    text("ok_group"),
                ]),
                row(vec![
                    file_cell("g2b.rs"),
                    text("pre_gamma_suf"),
                    text("ok_group"),
                ]),
                row(vec![
                    file_cell("g3.rs"),
                    text("pre_skip_suf"),
                    text("ignored"),
                ]),
            ],
        ),
        table(
            "host.limits",
            &["group", "min-count", "max-count"],
            vec![
                row(vec![
                    text("too_few"),
                    CompareCell::Number(2_i64),
                    CompareCell::Number(5_i64),
                ]),
                row(vec![
                    text("ok_group"),
                    CompareCell::Number(2_i64),
                    CompareCell::Number(3_i64),
                ]),
                row(vec![
                    text("ignored"),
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
        rel_schema(
            "host.items",
            &[
                ("file", CompareCellType::File),
                ("key", CompareCellType::Text),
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
    params.bind_text_list("excluded_groups", &["ignored"]);
    let plan = plan_compare(query, &schemas, &params);
    let svc = compare_factory::new(Off);
    let prog = svc
        .compile(&[plan])
        .expect("compile hosted multi-branch rule");
    assert_eq!(
        prog.clause_count(),
        Count(1_usize),
        "one compiled compare clause"
    );

    let tables = hosted_items_and_limits_tables();
    let hits = svc.execute(&prog, &tables).expect("execute hosted rule");
    assert_eq!(
        hits.len(),
        1_usize,
        "only out-of-bounds non-excluded group fires"
    );
    assert_eq!(hits[0].file.as_ref(), "g1.rs", "correct file emitted");
    assert_eq!(
        hits[0].cells.as_ref(),
        &[
            (Box::from("norm"), text("alpha")),
            (Box::from("tag"), text("too_few:alpha")),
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
    let planner = plan_factory::new(parser, Off);
    let vocab = sample_vocab();
    let qplan = planner
        .plan_query_with_capabilities(
            query.into(),
            &vocab,
            Count(4_usize),
            &[],
            &ParameterBindings::empty(),
            super::test_caps(),
        )
        .expect("plan end-to-end query");

    let cmp_svc = compare_factory::new(Off);
    let extract_prog = cmp_svc
        .compile_extract_with_capabilities(&[], super::test_caps(), &qplan.extract_plan)
        .expect("compile extract");
    let compare_prog = cmp_svc
        .compile(&[qplan.compare_plan])
        .expect("compile compare");

    let src_a = "fn foo() { 1 }";
    let src_b = "fn bar() { 1 }";
    let mut extracted = Vec::new();
    for (path, src) in [("src/a.rs", src_a), ("src/b.rs", src_b)] {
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
            trie_dispatch::factory::new(Off),
            eval,
            Off,
        );
        let dm = direct_factory::new(&provider, runner, Off);
        let mut scratch = dm.new_scratch();
        dm.extract_rows(
            &mut scratch,
            &extract_prog,
            FileContext::from(path),
            ByteSlice::from(src.as_bytes()),
            &mut extracted,
        )
        .expect("extract rows");
    }

    assert_eq!(
        extract_prog.relations().len(),
        1_usize,
        "one extracted relation header"
    );
    assert_eq!(extracted.len(), 2_usize, "two extracted function rows");
    let tables = extract_prog
        .build_tables(&extracted)
        .expect("build extracted tables");
    let hits = cmp_svc
        .execute(&compare_prog, &tables)
        .expect("execute compare");
    assert_eq!(hits.len(), 1_usize, "one cross-file duplicate body finding");
    assert_eq!(hits[0].file.as_ref(), "src/a.rs", "emitted on earlier file");
    assert_eq!(
        hits[0].cells.as_ref(),
        &[
            (Box::from("dup_in"), text("src/b.rs")),
            (Box::from("dup_fn"), text("bar")),
        ],
        "structured payload matches"
    );
}
