//! Unit tests proving static host parameter recursion and node budgets.

use super::schema::{MAX_PARAM_DEPTH, MAX_PARAM_NODES, ParamLimits};

#[test]
fn param_limits_hold_canonical_depth_and_node_budgets() {
    let limits = ParamLimits {
        max_depth: MAX_PARAM_DEPTH,
        max_nodes: MAX_PARAM_NODES,
    };
    assert_eq!(limits.max_depth, 32_usize);
    assert_eq!(limits.max_nodes, 4_096_usize);
}
