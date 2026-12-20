//! Plain data types for fragment statement lowering.
use ryo_operators::compare::types::PlanConstant;

/// Lowered parameter values for a fragment invocation in declaration order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FragmentParameters(pub Vec<PlanConstant>);
