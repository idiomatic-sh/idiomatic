//! Fused syntax pass over a worker's current selection.
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::run::concepts::prefix::types::PrefixScratch;
use crate::run::types::{NativeExtent, PrefixPassInput};
use crate::steps::types::RelationInput;

/// Evaluation over active syntax matchers.
pub(crate) trait ActivePass {
    /// Execute one fused single-pass scan over `input.tree` for all active matchers in `scratch.active_list`.
    fn run_active_pass(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        scratch: &mut PrefixScratch,
    );
    /// Scan all present syntax kinds.
    fn scan_kind_buckets(
        &self,
        input: &PrefixPassInput<'_>,
        program: &SyntaxPrefixProgram,
        own_end: ryo_table::table::types::Position,
        has_embedded: ryo_tree::tree_read::types::Presence,
        scratch: &mut PrefixScratch,
    );
    /// Evaluate one borrowed bucket in the current file.
    fn eval_kind_bucket(
        &self,
        input: &PrefixPassInput<'_>,
        program: &SyntaxPrefixProgram,
        bucket: &super::types::KindBucketSlice<'_>,
        scratch: &mut PrefixScratch,
    );
}
