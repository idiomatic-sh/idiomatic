//! A one-shot scan over the selected relation extents.
use crate::prepare::types::PreparedProgram;
use crate::run::types::PrefixPassInput;

/// The pass owns its relation provider and holds an exclusive loan of the active selection.
pub trait PrefixPassServicePort {
    /// Run the matchers selected by roots or by an explicit node list, including an empty selection.
    fn execute_active_pass(self, program: &PreparedProgram, input: &PrefixPassInput<'_>);
}
