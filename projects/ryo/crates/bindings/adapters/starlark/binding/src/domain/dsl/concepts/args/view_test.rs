//! Behavioral proof for `ArgsView` and `KwargRoleView`.

use super::super::super::constants;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput};
use super::super::ir_ids::types::StarAttr;
use super::types::{KwargRole, ReservedKwargs};
use super::view::{ArgsView, KwargRoleView};
use ryo::query::select::Kinds;

#[test]
fn parses_kind_selections_and_reserved_kwargs() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("ident"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    assert_eq!(
        ArgsView(&input)
            .parse_kind_selection(
                ArgIdx(0_usize),
                DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
            )
            .map(|parsed| parsed.kinds),
        Ok(Kinds::one("ident"))
    );
    assert_eq!(
        KwargRoleView(ReservedKwargs::Kind).classify(StarAttr("kind")),
        KwargRole::Reserved
    );
}
