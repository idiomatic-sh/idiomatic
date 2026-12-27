//! Deterministic bounded-work and O(N) linearity property tests for `DirectMatchService`.

mod fuzzer;
mod p0_linear_and_iterative;
mod tree;

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::concepts::vm_ir::trie::TrieNode;
use super::harness::{DirectTestError, QuietKit, make_leaf_node, make_node};
use ryo_language::{FieldCode, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchPlan, MatchProperty, MatchValue,
    Navigation, Seal, StructuralFactValue, StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use tree::{
    CountingProvider, edge, execute_counted, keyed_edge, match_node, plan, push_bytes, ratio_f64,
    report_line,
};

/// Build a wide container `dict(kind=1)` with `count` `tuple(kind=2)` children in `field=1`.
fn build_wide_dict(count: usize) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity(count * 8_usize);
    let mut nodes = vec![
        make_node(0_u16, 0_u16, 0_u32, 0_u32, vec![1_usize]),
        make_node(1_u16, 0_u16, 0_u32, 0_u32, Vec::with_capacity(count)),
    ];
    let mut children = Vec::with_capacity(count);
    for idx in 0_usize..count {
        let name = format!("key_{:03}", idx / 2_usize);
        let (start, end) = push_bytes(&mut src, name.as_bytes());
        children.push(nodes.len());
        nodes.push(make_leaf_node(2_u16, 1_u16, start, end, &name));
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].children = children;
    (CountingProvider::new(nodes), src)
}

/// Verify `match k2: tuple { parent dict { keys: k1: tuple } }` with keyed `StaticName` equality.
fn check_parent_multi_field_keyed(
    caps: ProviderCapabilities,
    keys_field: FieldCode,
    prov_100: &CountingProvider,
    src_100: &[u8],
    prov_400: &CountingProvider,
    src_400: &[u8],
) -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let keyed_plan = plan(
        match_node(
            2_u16,
            Vec::new(),
            vec![edge(
                Navigation::Parent,
                Seal::Exists,
                match_node(
                    1_u16,
                    Vec::new(),
                    vec![keyed_edge(
                        Navigation::Field(keys_field),
                        Seal::Exists,
                        EdgeKey::Equal {
                            sibling: Count(1_usize),
                            owner: Count(0_usize),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        match_node(
                            2_u16,
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Operand(Count(1_usize)),
                        ),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        vec![MatchCondition {
            left: MatchValue::Read(Count(1_usize), MatchProperty::Start),
            comparison: Comparison::Less,
            right: MatchValue::Read(Count(0_usize), MatchProperty::Start),
        }],
    );
    let keyed_prog = compiler.compile_with_capabilities(&[], caps, &[keyed_plan])?;
    assert!(
        !keyed_prog
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == keys_field)),
        "multi-valued keys field must never be expanded inside Parent trie ascent"
    );
    let (hits_100, cnt_100) = execute_counted(&keyed_prog, prov_100, "dict.py", src_100)?;
    let (hits_400, cnt_400) = execute_counted(&keyed_prog, prov_400, "dict.py", src_400)?;
    assert_eq!(hits_100.len(), 50_usize, "K=100 has 50 duplicate pairs");
    assert_eq!(hits_400.len(), 200_usize, "K=400 has 200 duplicate pairs");
    let pf_ratio = ratio_f64(cnt_400.parent_field_work(), cnt_100.parent_field_work());
    let tot_ratio = ratio_f64(cnt_400.total_tree_ops(), cnt_100.total_tree_ops());
    report_line(&format!(
        "[bounded_work] 1A parent+multi_field(keyed): pf_work(400/100)={}/{} ({pf_ratio:.2}x), total(400/100)={}/{} ({tot_ratio:.2}x)",
        cnt_400.parent_field_work(),
        cnt_100.parent_field_work(),
        cnt_400.total_tree_ops(),
        cnt_100.total_tree_ops(),
    ));
    assert!(
        pf_ratio <= 5.0_f64,
        "parent+multi_field keyed work ratio {pf_ratio:.2}x exceeded 5.0x"
    );
    assert!(
        tot_ratio <= 5.0_f64,
        "parent+multi_field keyed total ratio {tot_ratio:.2}x exceeded 5.0x"
    );
    Ok(())
}

/// Verify `match k2: tuple { parent dict { keys: tuple } }` existence stays linear.
fn check_parent_multi_field_exists(
    caps: ProviderCapabilities,
    keys_field: FieldCode,
    prov_100: &CountingProvider,
    src_100: &[u8],
    prov_400: &CountingProvider,
    src_400: &[u8],
) -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let exists_plan = plan(
        match_node(
            2_u16,
            Vec::new(),
            vec![edge(
                Navigation::Parent,
                Seal::Exists,
                match_node(
                    1_u16,
                    Vec::new(),
                    vec![edge(
                        Navigation::Field(keys_field),
                        Seal::Exists,
                        match_node(2_u16, Vec::new(), Vec::new(), CaptureMode::Local),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let exists_prog = compiler.compile_with_capabilities(&[], caps, &[exists_plan])?;
    let (hits_100, cnt_100) = execute_counted(&exists_prog, prov_100, "dict.py", src_100)?;
    let (hits_400, cnt_400) = execute_counted(&exists_prog, prov_400, "dict.py", src_400)?;
    assert_eq!(hits_100.len(), 100_usize, "all 100 keys satisfy existence");
    assert_eq!(hits_400.len(), 400_usize, "all 400 keys satisfy existence");
    let pf_ratio = ratio_f64(cnt_400.parent_field_work(), cnt_100.parent_field_work());
    let tot_ratio = ratio_f64(cnt_400.total_tree_ops(), cnt_100.total_tree_ops());
    report_line(&format!(
        "[bounded_work] 1B parent+multi_field(exists): pf_work(400/100)={}/{} ({pf_ratio:.2}x), total(400/100)={}/{} ({tot_ratio:.2}x)",
        cnt_400.parent_field_work(),
        cnt_100.parent_field_work(),
        cnt_400.total_tree_ops(),
        cnt_100.total_tree_ops(),
    ));
    assert!(
        pf_ratio <= 5.0_f64,
        "parent+multi_field exists work ratio {pf_ratio:.2}x exceeded 5.0x"
    );
    assert!(
        tot_ratio <= 5.0_f64,
        "parent+multi_field exists total ratio {tot_ratio:.2}x exceeded 5.0x"
    );
    Ok(())
}

#[test]
fn parent_ascent_multi_valued_field_is_linear() -> Result<(), DirectTestError> {
    let keys_field = FieldCode(1_u16);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY.with(keys_field),
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let (prov_100, src_100) = build_wide_dict(100_usize);
    let (prov_400, src_400) = build_wide_dict(400_usize);
    check_parent_multi_field_keyed(caps, keys_field, &prov_100, &src_100, &prov_400, &src_400)?;
    check_parent_multi_field_exists(caps, keys_field, &prov_100, &src_100, &prov_400, &src_400)
}

/// Build container `kind=1` with `count` children of `kind=10` plus one `kind=11` and one `kind=12`.
fn build_wide_child_kind_tree(count: usize, field: u16) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity((count + 4_usize) * 4_usize);
    let mut nodes = vec![
        make_node(0_u16, 0_u16, 0_u32, 0_u32, vec![1_usize]),
        make_node(
            1_u16,
            0_u16,
            0_u32,
            0_u32,
            Vec::with_capacity(count + 2_usize),
        ),
    ];
    nodes[1_usize].fact_name = Some(String::from("box"));
    let mut children = Vec::with_capacity(count + 2_usize);
    for _ in 0_usize..count {
        let (start, end) = push_bytes(&mut src, b"item");
        children.push(nodes.len());
        nodes.push(make_leaf_node(10_u16, field, start, end, "item"));
    }
    for extra_kind in [11_u16, 12_u16] {
        let (start, end) = push_bytes(&mut src, b"tail");
        children.push(nodes.len());
        nodes.push(make_leaf_node(extra_kind, field, start, end, "tail"));
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].children = children;
    (CountingProvider::new(nodes), src)
}

#[test]
fn child_kind_fanout_dedup_is_linear() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let plans: Vec<MatchPlan> = [10_u16, 11_u16, 12_u16, 13_u16]
        .into_iter()
        .map(|child_kind| {
            plan(
                match_node(
                    1_u16,
                    Vec::new(),
                    vec![edge(
                        Navigation::Child,
                        Seal::Exists,
                        match_node(child_kind, Vec::new(), Vec::new(), CaptureMode::Local),
                    )],
                    CaptureMode::Project,
                ),
                Vec::new(),
            )
        })
        .collect();
    let prog = compiler.compile_with_capabilities(&[], super::harness::test_caps(), &plans)?;
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::ChildKind { .. })),
        "4 has-<kind> clauses must compile to TrieNode::ChildKind"
    );

    let (prov_100, src_100) = build_wide_child_kind_tree(100_usize, 0_u16);
    let (prov_400, src_400) = build_wide_child_kind_tree(400_usize, 0_u16);
    let (hits_100, cnt_100) = execute_counted(&prog, &prov_100, "ck.rs", &src_100)?;
    let (hits_400, cnt_400) = execute_counted(&prog, &prov_400, "ck.rs", &src_400)?;
    assert_eq!(hits_100.len(), 3_usize, "kinds 10, 11, 12 match; 13 misses");
    assert_eq!(hits_400.len(), 3_usize, "kinds 10, 11, 12 match; 13 misses");
    let ratio = ratio_f64(cnt_400.total_tree_ops(), cnt_100.total_tree_ops());
    report_line(&format!(
        "[bounded_work] 2 child_kind_fanout: work(400/100)={}/{} ({ratio:.2}x)",
        cnt_400.total_tree_ops(),
        cnt_100.total_tree_ops(),
    ));
    assert!(
        ratio <= 5.0_f64,
        "ChildKind fan-out work ratio {ratio:.2}x exceeded 5.0x"
    );
    Ok(())
}

#[test]
fn multi_valued_field_terminal_leaf_existence_is_linear() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let items_field = FieldCode(1_u16);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY.with(items_field),
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let plans: Vec<MatchPlan> = [10_u16, 11_u16, 12_u16, 13_u16]
        .into_iter()
        .map(|child_kind| {
            plan(
                match_node(
                    1_u16,
                    Vec::new(),
                    vec![edge(
                        Navigation::Field(items_field),
                        Seal::Exists,
                        match_node(child_kind, Vec::new(), Vec::new(), CaptureMode::Local),
                    )],
                    CaptureMode::Project,
                ),
                Vec::new(),
            )
        })
        .collect();
    let prog = compiler.compile_with_capabilities(&[], caps, &plans)?;
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == items_field)),
        "multi-valued field kind-existence clauses must compile to TrieNode::Field"
    );

    let (prov_100, src_100) = build_wide_child_kind_tree(100_usize, 1_u16);
    let (prov_400, src_400) = build_wide_child_kind_tree(400_usize, 1_u16);
    let (hits_100, cnt_100) = execute_counted(&prog, &prov_100, "mvf.rs", &src_100)?;
    let (hits_400, cnt_400) = execute_counted(&prog, &prov_400, "mvf.rs", &src_400)?;
    assert_eq!(hits_100.len(), 3_usize, "kinds 10, 11, 12 match; 13 misses");
    assert_eq!(hits_400.len(), 3_usize, "kinds 10, 11, 12 match; 13 misses");
    let ratio = ratio_f64(cnt_400.total_tree_ops(), cnt_100.total_tree_ops());
    report_line(&format!(
        "[bounded_work] 3 multi_field_terminal_leaf: work(400/100)={}/{} ({ratio:.2}x), node_calls={}/{}",
        cnt_400.total_tree_ops(),
        cnt_100.total_tree_ops(),
        cnt_400.node_calls,
        cnt_100.node_calls,
    ));
    assert!(
        ratio <= 5.0_f64,
        "multi-valued field terminal-leaf work ratio {ratio:.2}x exceeded 5.0x"
    );
    Ok(())
}

/// Build container `kind=1` with `count` siblings (`kind=2`): half duplicate pairs, half unique.
fn build_keyed_sibling_tree(count: usize) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity(count * 10_usize);
    let mut nodes = vec![
        make_node(0_u16, 0_u16, 0_u32, 0_u32, vec![1_usize]),
        make_node(1_u16, 0_u16, 0_u32, 0_u32, Vec::with_capacity(count)),
    ];
    let mut children = Vec::with_capacity(count);
    let half = count / 2_usize;
    for idx in 0_usize..count {
        let name = if idx < half {
            format!("dup_{:03}", idx / 2_usize)
        } else {
            format!("uniq_{idx:03}")
        };
        let (start, end) = push_bytes(&mut src, name.as_bytes());
        children.push(nodes.len());
        nodes.push(make_leaf_node(2_u16, 0_u16, start, end, &name));
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].children = children;
    (CountingProvider::new(nodes), src)
}

#[test]
fn keyed_sibling_join_is_linear() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let sib_plan = plan(
        match_node(
            2_u16,
            Vec::new(),
            vec![keyed_edge(
                Navigation::After,
                Seal::Exists,
                EdgeKey::Equal {
                    sibling: Count(1_usize),
                    owner: Count(0_usize),
                    property: MatchProperty::Fact(SyntaxProperty::StaticName),
                },
                match_node(
                    2_u16,
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Operand(Count(1_usize)),
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let prog = compiler.compile_with_capabilities(&[], super::harness::test_caps(), &[sib_plan])?;

    let (prov_100, src_100) = build_keyed_sibling_tree(100_usize);
    let (prov_400, src_400) = build_keyed_sibling_tree(400_usize);
    let (hits_100, cnt_100) = execute_counted(&prog, &prov_100, "sib.ts", &src_100)?;
    let (hits_400, cnt_400) = execute_counted(&prog, &prov_400, "sib.ts", &src_400)?;
    assert_eq!(
        hits_100.len(),
        25_usize,
        "K=100 has 25 duplicate-second hits"
    );
    assert_eq!(
        hits_400.len(),
        100_usize,
        "K=400 has 100 duplicate-second hits"
    );
    let ratio = ratio_f64(cnt_400.total_tree_ops(), cnt_100.total_tree_ops());
    report_line(&format!(
        "[bounded_work] 4 keyed_sibling_join: work(400/100)={}/{} ({ratio:.2}x), facts={}/{}",
        cnt_400.total_tree_ops(),
        cnt_100.total_tree_ops(),
        cnt_400.total_fact_ops(),
        cnt_100.total_fact_ops(),
    ));
    assert!(
        ratio <= 5.5_f64,
        "keyed sibling join work ratio {ratio:.2}x exceeded 5.5x"
    );
    Ok(())
}

/// Build `count` wrapper nodes (`kind=1`), each with `func(field=1, kind=2)` and `arg(field=2, kind=3)`.
fn build_wrapper_func_tree(count: usize) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity(count * 14_usize);
    let mut nodes = vec![make_node(
        0_u16,
        0_u16,
        0_u32,
        0_u32,
        Vec::with_capacity(count),
    )];
    let mut wrappers = Vec::with_capacity(count);
    for idx in 0_usize..count {
        let name = if idx.is_multiple_of(2_usize) {
            format!("fn_{:02}", (idx / 2_usize) % 32_usize)
        } else {
            format!("miss_{:02}", (idx / 2_usize) % 32_usize)
        };
        let (fn_start, fn_end) = push_bytes(&mut src, name.as_bytes());
        let (arg_start, arg_end) = push_bytes(&mut src, b"arg");
        let wrapper_idx = nodes.len();
        let func_idx = wrapper_idx + 1_usize;
        let arg_idx = wrapper_idx + 2_usize;
        wrappers.push(wrapper_idx);
        nodes.push(make_node(
            1_u16,
            0_u16,
            fn_start,
            arg_end,
            vec![func_idx, arg_idx],
        ));
        nodes.push(make_leaf_node(2_u16, 1_u16, fn_start, fn_end, &name));
        nodes.push(make_leaf_node(3_u16, 2_u16, arg_start, arg_end, "arg"));
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    nodes[0_usize].children = wrappers;
    (CountingProvider::new(nodes), src)
}

/// Build 32 `Field -> Split(StaticName)` plans and 32 `Parent -> Field -> Split(StaticName)` plans.
fn build_wrapper_split_plans(func_field: FieldCode) -> Vec<MatchPlan> {
    let mut plans = Vec::with_capacity(64_usize);
    for idx in 0_usize..32_usize {
        let target_name = format!("fn_{idx:02}");
        let make_func = |name: String| {
            match_node(
                2_u16,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from(name)),
                }],
                Vec::new(),
                CaptureMode::Local,
            )
        };
        plans.push(plan(
            match_node(
                1_u16,
                Vec::new(),
                vec![edge(
                    Navigation::Field(func_field),
                    Seal::Exists,
                    make_func(target_name.clone()),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
        ));
        plans.push(plan(
            match_node(
                3_u16,
                Vec::new(),
                vec![edge(
                    Navigation::Parent,
                    Seal::Exists,
                    match_node(
                        1_u16,
                        Vec::new(),
                        vec![edge(
                            Navigation::Field(func_field),
                            Seal::Exists,
                            make_func(target_name),
                        )],
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
        ));
    }
    plans
}

#[test]
fn nested_field_split_and_single_valued_parent_field_is_linear() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let func_field = FieldCode(1_u16);
    let plans = build_wrapper_split_plans(func_field);
    let prog = compiler.compile_with_capabilities(&[], super::harness::test_caps(), &plans)?;
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == func_field)),
        "expected TrieNode::Field for single-valued func"
    );
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Parent { .. })),
        "expected TrieNode::Parent for single-valued Parent->Field"
    );
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Split { .. })),
        "expected TrieNode::Split for 32-entry StaticName table"
    );

    let (prov_100, src_100) = build_wrapper_func_tree(100_usize);
    let (prov_400, src_400) = build_wrapper_func_tree(400_usize);
    let nodes_100 = prov_100.nodes.len();
    let nodes_400 = prov_400.nodes.len();
    let (hits_100, cnt_100) = execute_counted(&prog, &prov_100, "wrap.rs", &src_100)?;
    let (hits_400, cnt_400) = execute_counted(&prog, &prov_400, "wrap.rs", &src_400)?;
    assert_eq!(
        hits_100.len(),
        100_usize,
        "50 wrapper + 50 arg hits for K=100"
    );
    assert_eq!(
        hits_400.len(),
        400_usize,
        "200 wrapper + 200 arg hits for K=400"
    );
    let ratio = ratio_f64(cnt_400.total_tree_ops(), cnt_100.total_tree_ops());
    let facts_per_node_100 = ratio_f64(cnt_100.total_fact_ops(), nodes_100);
    let facts_per_node_400 = ratio_f64(cnt_400.total_fact_ops(), nodes_400);
    report_line(&format!(
        "[bounded_work] 5 field_split+parent_field: work(400/100)={}/{} ({ratio:.2}x), facts/node={facts_per_node_100:.2}/{facts_per_node_400:.2}",
        cnt_400.total_tree_ops(),
        cnt_100.total_tree_ops(),
    ));
    assert!(
        ratio <= 5.0_f64,
        "Field->Split & Parent->Field ratio {ratio:.2}x exceeded 5.0x"
    );
    assert!(
        cnt_100.total_fact_ops() <= 3_usize * nodes_100,
        "fact_calls_per_node on K=100 was {facts_per_node_100:.2} (> 3)"
    );
    assert!(
        cnt_400.total_fact_ops() <= 3_usize * nodes_400,
        "fact_calls_per_node on K=400 was {facts_per_node_400:.2} (> 3)"
    );
    Ok(())
}

/// Build a 500-node tree rooted at `kind=2` with child `oa(kind=3)` and 477 `kind=4` descendants.
fn build_500_node_ancestor_tree(include_openapi: bool) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity(4_096_usize);
    let oa_name = if include_openapi {
        "openapi"
    } else {
        "swagger"
    };
    let (oa_start, oa_end) = push_bytes(&mut src, oa_name.as_bytes());
    let mut nodes = vec![
        make_node(0_u16, 0_u16, 0_u32, 0_u32, vec![1_usize]),
        make_node(2_u16, 0_u16, 0_u32, 0_u32, vec![2_usize]),
        make_leaf_node(3_u16, 0_u16, oa_start, oa_end, oa_name),
    ];
    let mut groups = Vec::new();
    for group_idx in 0_usize..20_usize {
        let group_node = nodes.len();
        groups.push(group_node);
        nodes.push(make_node(5_u16, 0_u16, 0_u32, 0_u32, Vec::new()));
        let mut group_kids = Vec::new();
        let target_in_group = if group_idx < 17_usize {
            24_usize
        } else {
            23_usize
        };
        for item_idx in 0_usize..target_in_group {
            let label = format!("node_{group_idx}_{item_idx}");
            let (start, end) = push_bytes(&mut src, label.as_bytes());
            let kid = nodes.len();
            group_kids.push(kid);
            nodes.push(make_leaf_node(4_u16, 0_u16, start, end, &label));
        }
        nodes[group_node].children = group_kids;
    }
    assert_eq!(nodes.len(), 500_usize, "expected exactly 500 nodes");
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].facts.span.end = Offset(total_end);
    nodes[1_usize].children.extend(groups);
    (CountingProvider::new(nodes), src)
}

#[test]
fn file_level_static_name_positive_ancestor_screening_skips_walk() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let anc_plan = plan(
        match_node(
            4_u16,
            Vec::new(),
            vec![edge(
                Navigation::Ancestor,
                Seal::Exists,
                match_node(
                    2_u16,
                    Vec::new(),
                    vec![edge(
                        Navigation::Child,
                        Seal::Exists,
                        match_node(
                            3_u16,
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Operand(Count(1_usize)),
                        ),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        vec![MatchCondition {
            left: MatchValue::Read(
                Count(1_usize),
                MatchProperty::Fact(SyntaxProperty::StaticName),
            ),
            comparison: Comparison::Equal,
            right: MatchValue::Bytes(WordText::from("openapi")),
        }],
    );
    let prog = compiler.compile_with_capabilities(&[], caps, &[anc_plan])?;

    let (miss_prov, miss_src) = build_500_node_ancestor_tree(false);
    let (miss_hits, miss_cnt) = execute_counted(&prog, &miss_prov, "spec.yaml", &miss_src)?;
    assert!(miss_hits.is_empty(), "screened-out file must emit 0 hits");
    assert_eq!(
        miss_cnt.parses, 0_usize,
        "screened-out file must not open tree"
    );
    assert_eq!(miss_cnt.children_calls, 0_usize, "children_calls must be 0");
    assert_eq!(miss_cnt.fact_calls, 0_usize, "fact_calls must be 0");
    assert_eq!(
        miss_cnt.with_fact_bytes_calls, 0_usize,
        "with_fact_bytes_calls must be 0"
    );
    assert_eq!(miss_cnt.node_calls, 0_usize, "node_calls must be 0");
    assert_eq!(miss_cnt.total_tree_ops(), 0_usize, "all tree ops must be 0");

    let (hit_prov, hit_src) = build_500_node_ancestor_tree(true);
    let (pos_hits, pos_cnt) = execute_counted(&prog, &hit_prov, "spec.yaml", &hit_src)?;
    assert_eq!(pos_cnt.parses, 1_usize, "matching file parses once");
    assert_eq!(
        pos_hits.len(),
        477_usize,
        "all 477 kind=4 nodes under openapi root match"
    );
    report_line(&format!(
        "[bounded_work] 6 ancestor_screen: screened_ops={}, matched_ops={} ({} hits)",
        miss_cnt.total_tree_ops(),
        pos_cnt.total_tree_ops(),
        pos_hits.len(),
    ));
    Ok(())
}
