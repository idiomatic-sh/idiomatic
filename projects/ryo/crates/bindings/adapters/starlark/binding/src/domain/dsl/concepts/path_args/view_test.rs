//! Behavioral proof for `PathArgsView`.

use super::super::super::constants;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgLookup, ArgNode, CallInput};
use super::super::ir_handle::types::StarPath;
use super::super::ir_ids::types::{StarAttr, StarText};
use super::view::PathArgsView;

#[test]
fn parses_outside_path_and_direct_default() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("function"))],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let budget = DslByteBudget(constants::MAX_DSL_NATIVE_BYTES);
    assert_eq!(
        PathArgsView(&input).parse_edge_path_kwargs(ArgLookup::Absent, ArgLookup::Absent, budget),
        Ok(StarPath::Direct)
    );
    assert_eq!(
        PathArgsView(&input).parse_outside_path(ArgIdx(0_usize), budget),
        Ok(StarPath::Outside(vec![StarText(Box::from("function"))]))
    );
}
