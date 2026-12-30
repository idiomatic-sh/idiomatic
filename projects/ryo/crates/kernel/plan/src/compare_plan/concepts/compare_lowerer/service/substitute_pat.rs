//! Iterative in-place parameter substitution for owned `WrittenPattern` trees.

use super::super::super::super::errors::ComparePlanError;
use super::super::types::BoundParams;
use super::substitute_leaf;
use ryo_ryoql::pattern::types::WrittenPattern;
use std::mem;

/// Iteratively substitute `$param` references throughout an owned `WrittenPattern`.
pub(super) fn substitute_pattern(
    mut tree: WrittenPattern,
    env: &BoundParams<'_>,
) -> Result<WrittenPattern, ComparePlanError> {
    let mut stack: Vec<&mut WrittenPattern> = Vec::with_capacity(8_usize);
    stack.push(&mut tree);
    while let Some(cur) = stack.pop() {
        let raw_props = mem::take(&mut cur.properties);
        cur.properties = raw_props
            .into_iter()
            .map(|prop| substitute_leaf::substitute_node_property(prop, env))
            .collect::<Result<Vec<_>, ComparePlanError>>()?;
        stack.extend(
            cur.edge_alternatives
                .iter_mut()
                .rev()
                .flat_map(|branch| branch.iter_mut().rev())
                .map(|edge| &mut edge.target),
        );
        stack.extend(cur.edges.iter_mut().rev().map(|edge| &mut edge.target));
    }
    Ok(tree)
}
