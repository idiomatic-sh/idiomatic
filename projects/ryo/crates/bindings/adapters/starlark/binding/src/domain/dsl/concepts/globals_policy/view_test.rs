//! Behavioral proof for `GlobalsPolicyView`.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, PolicyGlobal, RyoData};
use super::super::ir_handle::types::{StarSuppressScope, StarSuppression};
use super::super::ir_ids::types::{StarAttr, StarText};
use super::view::GlobalsPolicyView;

#[test]
fn builds_scoped_suppression_policy() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("allow"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    assert_eq!(
        GlobalsPolicyView(&input).invoke_cfg_and_policy(
            PolicyGlobal::SuppressScoped,
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        ),
        Ok(RyoData::from(StarSuppression::Scoped {
            argument: StarText(Box::from("allow")),
            scope: StarSuppressScope::Finding,
        }))
    );
}

#[test]
fn suppress_scoped_enforces_exact_len_plus_64_budget_boundary_directly() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("allow"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    let exact_ok = GlobalsPolicyView(&input)
        .invoke_cfg_and_policy(PolicyGlobal::SuppressScoped, DslByteBudget(69_usize));
    assert_eq!(
        exact_ok,
        Ok(RyoData::from(StarSuppression::Scoped {
            argument: StarText(Box::from("allow")),
            scope: StarSuppressScope::Finding,
        }))
    );
    let one_byte_short = GlobalsPolicyView(&input)
        .invoke_cfg_and_policy(PolicyGlobal::SuppressScoped, DslByteBudget(68_usize));
    assert!(
        matches!(&one_byte_short, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
        "suppress_scoped('allow') with budget=68 (between len+24=29 and len+64=69) must reject inside per-op guard, got {one_byte_short:?}"
    );
}
