//! A one-shot scan over the selected relation extents.
use crate::prepare::types::PreparedProgram;
use crate::run::types::PrefixPassInput;
use crate::steps::types::PlanNodeId;

/// The pass owns its relation provider and holds an exclusive loan of the active selection.
pub trait PrefixPassServicePort {
    /// Run all matchers previously activated via `activate_root`.
    fn execute_active_pass(self, program: &PreparedProgram, input: &PrefixPassInput<'_>);
    /// Execute exactly the prefix matchers bound to the supplied nodes.
    fn run_prefix_pass(
        self,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
        input: &PrefixPassInput<'_>,
    );
}
