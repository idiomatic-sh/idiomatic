//! Behavioral proof for `OpsCrossView` and `ArenaCostView` footprint propagation.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, NamedArg, RyoData, SelectorMethod};
use super::super::ir_handle::types::{SelectorFootprint, StarCross};
use super::super::ir_ids::types::{StarAttr, StarInt, TickCount};
use super::super::materialize::view::ArenaCostView;
use super::types::{CountMode, HasNoMode};
use super::view::{CrossKeyArgsView, OpsCrossView};
use ryo::query::select::{Cond, CountPred, CountSelector, NodeVar, PropRef, Property, Selector};

#[test]
fn classifies_cross_file_vs_single_file_modes() {
    let empty = CallInput {
        nodes: Vec::new(),
        pos: Vec::new(),
        named: Vec::new(),
    };
    assert_eq!(
        OpsCrossView(&empty).classify_has_no_mode(),
        HasNoMode::SingleOrDir
    );
    assert_eq!(
        OpsCrossView(&empty).classify_count_mode(),
        CountMode::SingleBranch
    );

    let with_by = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("text"))],
        pos: Vec::new(),
        named: vec![NamedArg {
            name: StarAttr("by"),
            value: ArgIdx(0_usize),
        }],
    };
    assert_eq!(
        OpsCrossView(&with_by).classify_count_mode(),
        CountMode::RepoBy
    );
}

#[test]
fn arena_cost_view_prices_exact_field_cond_and_per_node_deltas() {
    let base = ArenaCostView {
        nodes: TickCount(1_usize),
        conds: TickCount(0_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    let with_fields = ArenaCostView {
        nodes: TickCount(1_usize),
        conds: TickCount(0_usize),
        fields: TickCount(2_usize),
    }
    .footprint_for(TickCount(128_usize));
    assert_eq!(
        with_fields.bytes.0.saturating_sub(base.bytes.0),
        4_usize.saturating_mul(constants::MATERIALIZED_FIELD_BYTES),
        "2 fields must add exact 4-slot MATERIALIZED_FIELD_BYTES vector capacity"
    );

    let with_conds = ArenaCostView {
        nodes: TickCount(1_usize),
        conds: TickCount(129_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    assert_eq!(
        with_conds.bytes.0.saturating_sub(base.bytes.0),
        261_usize.saturating_mul(size_of::<Cond>()),
        "129 conds on 1 node must price 2*129 + 3*1 = 261 Cond slots (>= 256)"
    );

    let four_nodes_zero_conds = ArenaCostView {
        nodes: TickCount(4_usize),
        conds: TickCount(0_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    let four_nodes_four_conds = ArenaCostView {
        nodes: TickCount(4_usize),
        conds: TickCount(4_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    assert_eq!(
        four_nodes_four_conds
            .bytes
            .0
            .saturating_sub(four_nodes_zero_conds.bytes.0),
        20_usize.saturating_mul(size_of::<Cond>()),
        "4 conds spread across 4 nodes must price 2*4 + 3*4 = 20 Cond slots (>= 16)"
    );

    let fp = ArenaCostView {
        nodes: TickCount(1_usize),
        conds: TickCount(129_usize),
        fields: TickCount(2_usize),
    }
    .footprint_for(TickCount(128_usize));
    assert_eq!(fp.nodes, TickCount(1_usize));
    assert_eq!(fp.conds, TickCount(129_usize));
    assert_eq!(fp.fields, TickCount(2_usize));
    assert!(
        fp.bytes.0
            >= size_of::<Selector>()
                .saturating_add(256_usize.saturating_mul(size_of::<Cond>()))
                .saturating_add(4_usize.saturating_mul(constants::MATERIALIZED_FIELD_BYTES)),
        "ArenaCostView must price truthful size_of::<Selector>() plus power-of-two cond and field arenas, got {}",
        fp.bytes.0
    );
}

#[test]
fn arena_cost_view_upper_bounds_skewed_per_node_cond_partitions() {
    // Skewed partition [25, 1, 1, 1, 1, 1, 1, 1]: C=32, k=8, actual=60 slots, universal bound 2*32 + 3*8 = 88 >= 60.
    let eight_nodes_zero = ArenaCostView {
        nodes: TickCount(8_usize),
        conds: TickCount(0_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    let eight_nodes_32_conds = ArenaCostView {
        nodes: TickCount(8_usize),
        conds: TickCount(32_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    let skewed_8_delta = eight_nodes_32_conds
        .bytes
        .0
        .saturating_sub(eight_nodes_zero.bytes.0);
    assert_eq!(
        skewed_8_delta,
        88_usize.saturating_mul(size_of::<Cond>()),
        "skewed 8-node / 32-cond partition must price 88 Cond slots (>= 60 actual)"
    );
    assert!(skewed_8_delta >= 60_usize.saturating_mul(size_of::<Cond>()));

    // Skewed partition [17, 17]: C=34, k=2, actual=64 slots, universal bound 2*34 + 3*2 = 74 >= 64.
    let two_nodes_zero = ArenaCostView {
        nodes: TickCount(2_usize),
        conds: TickCount(0_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    let two_nodes_34_conds = ArenaCostView {
        nodes: TickCount(2_usize),
        conds: TickCount(34_usize),
        fields: TickCount(0_usize),
    }
    .footprint_for(TickCount(128_usize));
    assert_eq!(
        two_nodes_34_conds
            .bytes
            .0
            .saturating_sub(two_nodes_zero.bytes.0),
        74_usize.saturating_mul(size_of::<Cond>()),
        "skewed 2-node / 34-cond partition must price 74 Cond slots (>= 64 actual)"
    );
}

#[test]
fn cross_key_preflight_upper_bounds_tuple_and_literal_pair_expressions() {
    let root = NodeVar::root();
    // 1) by = [(1, 2)]: exact Phase-1 estimate = 4 * MATERIALIZED_MATCH_KEY_SIDE_BYTES + 192.
    let tuple_by = CallInput {
        nodes: vec![
            ArgNode::Int(StarInt(1_i64)),
            ArgNode::Int(StarInt(2_i64)),
            ArgNode::Tuple(vec![ArgIdx(0_usize), ArgIdx(1_usize)]),
            ArgNode::List(vec![ArgIdx(2_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let by_exact = 4_usize
        .saturating_mul(constants::MATERIALIZED_MATCH_KEY_SIDE_BYTES)
        .saturating_add(192_usize);
    let Err(DslError::Fault(by_msg)) = CrossKeyArgsView(&tuple_by).parse_by_keys(
        ArgIdx(3_usize),
        root,
        DslByteBudget(by_exact.saturating_sub(1_usize)),
    ) else {
        panic!("by=[(1, 2)] must reject 1 byte below exact preflight {by_exact}");
    };
    assert_eq!(by_msg.0.as_ref(), constants::ERR_NATIVE_BUDGET);
    let parsed_by = CrossKeyArgsView(&tuple_by)
        .parse_by_keys(ArgIdx(3_usize), root, DslByteBudget(by_exact))
        .expect("by=[(1, 2)] must succeed at exact preflight budget");
    assert_eq!(parsed_by.payload_bytes, TickCount(by_exact));

    // 2) on = [("x"*1000, "x"*1000)]: exact Phase-1 estimate = 4 * MATERIALIZED_KEY_PAIR_BYTES + 2128.
    let kilo = "x".repeat(1_000_usize);
    let pair_on = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr(kilo.as_str())),
            ArgNode::Tuple(vec![ArgIdx(0_usize), ArgIdx(0_usize)]),
            ArgNode::List(vec![ArgIdx(1_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let on_exact = 4_usize
        .saturating_mul(constants::MATERIALIZED_KEY_PAIR_BYTES)
        .saturating_add(2_128_usize);
    let Err(DslError::Fault(on_msg)) = CrossKeyArgsView(&pair_on).parse_match_keys(
        ArgIdx(2_usize),
        root,
        root,
        DslByteBudget(on_exact.saturating_sub(1_usize)),
    ) else {
        panic!("on=[('x'*1000, 'x'*1000)] must reject 1 byte below exact preflight {on_exact}");
    };
    assert_eq!(on_msg.0.as_ref(), constants::ERR_NATIVE_BUDGET);
    let parsed_on = CrossKeyArgsView(&pair_on)
        .parse_match_keys(ArgIdx(2_usize), root, root, DslByteBudget(on_exact))
        .expect("on=[('x'*1000, 'x'*1000)] must succeed at exact preflight budget");
    assert_eq!(parsed_on.payload_bytes, TickCount(on_exact));
}

#[test]
fn cross_with_fields_covers_multi_doubling() {
    let root = NodeVar::root();
    let count = CountSelector::count_by_many(
        Selector::ast("fn").bind(root),
        vec![PropRef::of(root, Property::Text)],
        CountPred::eq(1_usize),
    );
    let current = StarCross::Count {
        selector: Box::new(count),
        cursor_var: root,
        cross_field_count: TickCount(0_usize),
        cross_field_backing: TickCount(0_usize),
        footprint: SelectorFootprint {
            nodes: TickCount(1_usize),
            conds: TickCount(0_usize),
            fields: TickCount(0_usize),
            bytes: TickCount(1_024_usize),
        },
    };
    let budget = DslByteBudget(constants::MAX_DSL_NATIVE_BYTES);

    let seven_input = CallInput {
        nodes: vec![ArgNode::Int(StarInt(1_i64))],
        pos: Vec::new(),
        named: ["f1", "f2", "f3", "f4", "f5", "f6", "f7"]
            .into_iter()
            .map(|name| NamedArg {
                name: StarAttr(name),
                value: ArgIdx(0_usize),
            })
            .collect(),
    };
    let RyoData::Cross(after_7) = OpsCrossView(&seven_input)
        .invoke_cross(&current, SelectorMethod::WithFields, budget)
        .expect("add 7 fields")
    else {
        panic!("expected StarCross");
    };
    let eight_input = CallInput {
        nodes: vec![ArgNode::Int(StarInt(2_i64))],
        pos: Vec::new(),
        named: ["g1", "g2", "g3", "g4", "g5", "g6", "g7", "g8"]
            .into_iter()
            .map(|name| NamedArg {
                name: StarAttr(name),
                value: ArgIdx(0_usize),
            })
            .collect(),
    };
    let RyoData::Cross(after_15) = OpsCrossView(&eight_input)
        .invoke_cross(&after_7, SelectorMethod::WithFields, budget)
        .expect("add 8 more fields (7 -> 15)")
    else {
        panic!("expected StarCross");
    };
    let StarCross::Count {
        cross_field_count,
        cross_field_backing,
        ..
    } = after_15.as_ref()
    else {
        panic!("expected StarCross::Count");
    };
    assert_eq!(*cross_field_count, TickCount(15_usize));
    assert_eq!(
        *cross_field_backing,
        TickCount(30_usize.saturating_mul(constants::MATERIALIZED_FIELD_BYTES)),
        "7 -> 15 multi-doubling must price 30 slots (>= 28 actual)"
    );
}

#[test]
fn cross_with_fields_stays_linear_when_chained() {
    let root = NodeVar::root();
    let count = CountSelector::count_by_many(
        Selector::ast("fn").bind(root),
        vec![PropRef::of(root, Property::Text)],
        CountPred::eq(1_usize),
    );
    let mut current = StarCross::Count {
        selector: Box::new(count),
        cursor_var: root,
        cross_field_count: TickCount(0_usize),
        cross_field_backing: TickCount(0_usize),
        footprint: SelectorFootprint {
            nodes: TickCount(1_usize),
            conds: TickCount(0_usize),
            fields: TickCount(0_usize),
            bytes: TickCount(1_024_usize),
        },
    };
    let budget = DslByteBudget(constants::MAX_DSL_NATIVE_BYTES);
    let one_input = CallInput {
        nodes: vec![ArgNode::Int(StarInt(1_i64))],
        pos: Vec::new(),
        named: vec![NamedArg {
            name: StarAttr("k"),
            value: ArgIdx(0_usize),
        }],
    };
    for _ in 0_usize..20_usize {
        let RyoData::Cross(next) = OpsCrossView(&one_input)
            .invoke_cross(&current, SelectorMethod::WithFields, budget)
            .expect("chained single with_fields")
        else {
            panic!("expected StarCross");
        };
        current = (*next).clone();
    }
    let StarCross::Count {
        cross_field_backing: final_backing,
        footprint: final_fp,
        ..
    } = &current
    else {
        panic!("expected StarCross::Count");
    };
    assert_eq!(
        *final_backing,
        TickCount(40_usize.saturating_mul(constants::MATERIALIZED_FIELD_BYTES))
    );
    let expected_linear_bytes = 1_024_usize
        .saturating_add(40_usize.saturating_mul(constants::MATERIALIZED_FIELD_BYTES))
        .saturating_add(20_usize.saturating_mul(1_usize + 64_usize + 64_usize));
    assert_eq!(
        final_fp.bytes,
        TickCount(expected_linear_bytes),
        "20 chained with_fields calls must grow footprint.bytes strictly linearly without quadratic backing accumulation"
    );
}

#[test]
fn parse_by_keys_list_expr_exact_bytes_without_phantom_container_charge() {
    let input = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("x")),
            ArgNode::List(vec![ArgIdx(0_usize)]),
            ArgNode::List(vec![ArgIdx(1_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let exact = 4_usize
        .saturating_mul(constants::MATERIALIZED_MATCH_KEY_SIDE_BYTES)
        .saturating_add(89_usize);
    let parsed = CrossKeyArgsView(&input)
        .parse_by_keys(ArgIdx(2_usize), NodeVar::root(), DslByteBudget(exact))
        .expect("by=[['x']] must pass at exact 4*MatchKeySide + 89 budget without phantom 24 B container charge");
    assert_eq!(parsed.payload_bytes, TickCount(exact));
    let Err(DslError::Fault(msg)) = CrossKeyArgsView(&input).parse_by_keys(
        ArgIdx(2_usize),
        NodeVar::root(),
        DslByteBudget(exact.saturating_sub(1_usize)),
    ) else {
        panic!("by=[['x']] must reject at exact - 1 with ERR_NATIVE_BUDGET");
    };
    assert_eq!(msg.0.as_ref(), constants::ERR_NATIVE_BUDGET);
}

#[test]
fn parse_by_keys_tuple_4096_rejects_node_cap_in_phase_one() {
    let input = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("x")),
            ArgNode::Tuple(vec![ArgIdx(0_usize); constants::MAX_LOWER_NODES]),
            ArgNode::List(vec![ArgIdx(1_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let Err(DslError::Fault(msg)) = CrossKeyArgsView(&input).parse_by_keys(
        ArgIdx(2_usize),
        NodeVar::root(),
        DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
    ) else {
        panic!("by=[('x',)*4096] must reject in Phase-1 preflight with ERR_LOWER_NODES");
    };
    assert_eq!(msg.0.as_ref(), constants::ERR_LOWER_NODES);
}

#[test]
fn parse_by_keys_rejects_empty_tuple_set_row_and_prices_scalar_singleton_row() {
    let empty_row = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("a")),
            ArgNode::List(vec![ArgIdx(0_usize)]),
            ArgNode::List(Vec::new()),
            ArgNode::List(vec![ArgIdx(1_usize), ArgIdx(2_usize)]),
            ArgNode::List(vec![ArgIdx(3_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let Err(DslError::Fault(empty_msg)) = CrossKeyArgsView(&empty_row).parse_by_keys(
        ArgIdx(4_usize),
        NodeVar::root(),
        DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
    ) else {
        panic!("empty tuple-set row must reject in Phase-1 preflight");
    };
    assert!(
        empty_msg.0.contains("non-empty"),
        "expected non-empty list error, got {}",
        empty_msg.0
    );

    let mixed_rows = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("a")),
            ArgNode::List(vec![ArgIdx(0_usize)]),
            ArgNode::Text(StarAttr("b")),
            ArgNode::List(vec![ArgIdx(1_usize), ArgIdx(2_usize)]),
            ArgNode::List(vec![ArgIdx(3_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let exact = 4_usize
        .saturating_mul(constants::MATERIALIZED_MATCH_KEY_SIDE_BYTES)
        .saturating_add(64_usize)
        .saturating_add(24_usize + 1_usize + 24_usize)
        .saturating_add(24_usize + 1_usize + 24_usize);
    let parsed = CrossKeyArgsView(&mixed_rows)
        .parse_by_keys(ArgIdx(4_usize), NodeVar::root(), DslByteBudget(exact))
        .expect("mixed tuple-set with scalar singleton row must pass at exact budget");
    assert_eq!(parsed.payload_bytes, TickCount(exact));
    let Err(DslError::Fault(budget_msg)) = CrossKeyArgsView(&mixed_rows).parse_by_keys(
        ArgIdx(4_usize),
        NodeVar::root(),
        DslByteBudget(exact.saturating_sub(1_usize)),
    ) else {
        panic!("mixed tuple-set must reject at exact - 1 with ERR_NATIVE_BUDGET");
    };
    assert_eq!(budget_msg.0.as_ref(), constants::ERR_NATIVE_BUDGET);
}

#[test]
fn parse_match_keys_direct_tuple_preflights_both_sides_before_unpack() {
    let input = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("x")),
            ArgNode::Tuple(vec![ArgIdx(0_usize), ArgIdx(0_usize)]),
            ArgNode::Tuple(vec![ArgIdx(0_usize); constants::MAX_LOWER_NODES]),
            ArgNode::Tuple(vec![ArgIdx(1_usize), ArgIdx(2_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let Err(DslError::Fault(msg)) = CrossKeyArgsView(&input).parse_match_keys(
        ArgIdx(3_usize),
        NodeVar::root(),
        NodeVar::root(),
        DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
    ) else {
        panic!("direct on=((left), (right_4096)) must reject in Phase-1 with ERR_LOWER_NODES");
    };
    assert_eq!(msg.0.as_ref(), constants::ERR_LOWER_NODES);
}
