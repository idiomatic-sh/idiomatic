//! Fused syntax pass over a worker's current selection.
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::run::concepts::prefix::types::PrefixScratch;
use crate::run::types::{NativeExtent, PrefixPassInput};
use crate::steps::types::RelationInput;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;

/// Evaluation over active syntax matchers.
pub(crate) trait ActivePass {
    /// Execute one fused single-pass scan over `input.tree` for all active matchers in `scratch.active_list`.
    fn run_active_pass<T>(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_, T>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        scratch: &mut PrefixScratch,
    ) where
        T: TreeRead;
}
