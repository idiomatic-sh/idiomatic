//! Behavioral proof for `PredArgsView`.

use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput};
use super::super::ir_ids::types::StarInt;
use super::view::PredArgsView;
use ryo::query::select::{CountBound, CountPred};

#[test]
fn parses_count_bounds_and_count_predicates() {
    let input = CallInput {
        nodes: vec![ArgNode::Int(StarInt(2_i64))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    assert_eq!(
        PredArgsView(&input).parse_edge_count_bound(ArgIdx(0_usize)),
        Ok(CountBound::from(2_usize))
    );
    assert_eq!(
        PredArgsView(&input).parse_count_pred(ArgIdx(0_usize)),
        Ok(CountPred::eq(2_usize))
    );
}
