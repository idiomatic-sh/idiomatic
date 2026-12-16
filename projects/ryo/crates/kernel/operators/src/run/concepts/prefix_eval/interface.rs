//! Fused syntax pass over a worker's current selection.
use crate::prefix::types::PrefixScratch;
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::run::concepts::prefix_union::interface::PrefixUnionServicePort;
use crate::run::types::{NativeExtent, PrefixPassInput};
use crate::steps::types::RelationInput;
use instrumentation::Instruments;

/// Evaluation over active syntax matchers.
pub trait PrefixEvalServicePort {
    /// Observer used by each active scan.
    type Kit: Instruments;
    /// Union policy whose extent resolver seeds the worker's active matchers.
    type Unions: PrefixUnionServicePort;
    /// Share the same observer with the bound pass.
    fn observer(&self) -> &Self::Kit;
    /// Bind a single relation resolver and active matcher state for this pass.
    type Active<'a, F>: ActivePassServicePort + From<(&'a Self, &'a mut PrefixScratch, F)> + 'a
    where
        Self: 'a,
        F: FnMut(RelationInput) -> NativeExtent + 'a;
}

/// A one-shot scan with exclusive access to the current file's active matcher state.
pub trait ActivePassServicePort {
    /// Scan the input once for all active matchers and settle the detected matches.
    fn run_active_pass(self, program: &SyntaxPrefixProgram, input: &PrefixPassInput<'_>);
}
