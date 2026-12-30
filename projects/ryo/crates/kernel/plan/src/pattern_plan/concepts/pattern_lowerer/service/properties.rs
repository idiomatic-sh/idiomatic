//! Batch lowering of binding-local `NodeProperty` predicates onto a `StructuralMatch`.

use super::super::types::{PropertyEnv, ShapeTokenKind};
use super::property_tests;
use crate::pattern_plan::types::{MatchElement, PatternFault, StructuralMatch};
use ryo_ryoql::pattern::types::NodeProperty;

/// Validate and attach all binding-local `NodeProperty` predicates onto `shape`.
pub(super) fn apply_properties(
    env: &PropertyEnv<'_>,
    properties: &[NodeProperty],
    shape: &mut StructuralMatch,
) -> Result<(), PatternFault> {
    let token_kind = if shape.element == MatchElement::Token
        || (!shape.kinds.is_empty()
            && shape
                .kinds
                .iter()
                .all(|kind| usize::from(u16::from(*kind)) >= usize::from(env.node_count)))
    {
        ShapeTokenKind::TokenOnly
    } else {
        ShapeTokenKind::NonToken
    };
    for test in properties {
        property_tests::apply_one_property(env, test, shape, token_kind)?;
    }
    Ok(())
}
