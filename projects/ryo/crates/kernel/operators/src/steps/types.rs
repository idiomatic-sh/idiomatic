//! The position of an authored producer step.
/// A step's place in its plan's list of steps: the number every reader names it by. A step reads only
/// steps before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepNumber(usize);
impl From<usize> for StepNumber {
    fn from(value: usize) -> Self {
        Self(value)
    }
}
impl From<StepNumber> for usize {
    fn from(value: StepNumber) -> Self {
        value.0
    }
}

/// Identity of a caller-declared relation input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelationInput(u32);
impl From<u32> for RelationInput {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<RelationInput> for u32 {
    fn from(value: RelationInput) -> Self {
        value.0
    }
}

/// A node of a program, by its place in the program: earlier nodes have lower ids. Not a tree node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlanNodeId(u32);
impl From<u32> for PlanNodeId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<PlanNodeId> for u32 {
    fn from(value: PlanNodeId) -> Self {
        value.0
    }
}

/// Address of a node in a worker's or planner’s in-memory slice.
pub(crate) struct NodeAddress(pub usize);
impl From<PlanNodeId> for NodeAddress {
    fn from(node: PlanNodeId) -> Self {
        Self(usize::try_from(u32::from(node)).unwrap_or(usize::MAX))
    }
}

/// A source's place among an operator's ordered inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceOrdinal(usize);
impl From<usize> for SourceOrdinal {
    fn from(value: usize) -> Self {
        Self(value)
    }
}
impl From<SourceOrdinal> for usize {
    fn from(value: SourceOrdinal) -> Self {
        value.0
    }
}
