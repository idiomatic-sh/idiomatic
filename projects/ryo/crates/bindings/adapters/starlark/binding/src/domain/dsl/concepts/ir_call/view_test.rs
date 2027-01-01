//! Behavioral proof for zero-heap-allocation `ArgWalkView::estimate_bytes` across nested lists, tuples, and dicts.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_ids::types::{StarAttr, TickCount};
use super::types::{ArgIdx, ArgNode, CallInput, DictEntry};
use super::view::ArgWalkView;

#[test]
fn estimates_nested_lists_tuples_and_dicts_and_enforces_cap_incrementally() {
    let input = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("abcdef")),
            ArgNode::List(vec![ArgIdx(0_usize), ArgIdx(0_usize)]),
            ArgNode::Dict(vec![DictEntry {
                key: StarAttr("text"),
                value: ArgIdx(1_usize),
            }]),
            ArgNode::Tuple(vec![ArgIdx(2_usize)]),
        ],
        pos: vec![ArgIdx(3_usize)],
        named: Vec::new(),
    };
    let est = ArgWalkView(&input)
        .estimate_bytes(
            ArgIdx(3_usize),
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        )
        .expect("nested dict+list+tuple estimate");
    assert_eq!(est, TickCount(160_usize));

    let rejected = ArgWalkView(&input).estimate_bytes(ArgIdx(3_usize), DslByteBudget(100_usize));
    assert!(
        matches!(&rejected, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
        "exceeding cap inside nested dict must fail incrementally, got {rejected:?}"
    );
}

#[test]
fn handles_wide_32768_element_list_on_single_stack_frame_and_rejects_excess_depth() {
    let wide = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("x")),
            ArgNode::List(vec![ArgIdx(0_usize); 32_768_usize]),
        ],
        pos: vec![ArgIdx(1_usize)],
        named: Vec::new(),
    };
    let est = ArgWalkView(&wide)
        .estimate_bytes(
            ArgIdx(1_usize),
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        )
        .expect("wide 32768-element list must succeed with single stack frame");
    assert_eq!(est, TickCount(24_usize + 32_768_usize * 25_usize));

    let mut deep_nodes = Vec::with_capacity(70_usize);
    deep_nodes.push(ArgNode::Text(StarAttr("leaf")));
    for parent in 0_usize..68_usize {
        deep_nodes.push(ArgNode::List(vec![ArgIdx(parent)]));
    }
    let root = ArgIdx(deep_nodes.len().saturating_sub(1_usize));
    let deep = CallInput {
        nodes: deep_nodes,
        pos: vec![root],
        named: Vec::new(),
    };
    let too_deep =
        ArgWalkView(&deep).estimate_bytes(root, DslByteBudget(constants::MAX_DSL_NATIVE_BYTES));
    assert!(
        matches!(&too_deep, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_LOWER_DEPTH),
        "nesting beyond MAX_LOWER_DEPTH must fail cleanly, got {too_deep:?}"
    );
}
