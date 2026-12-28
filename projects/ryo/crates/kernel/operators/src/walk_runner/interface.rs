//! Stateless service port for single-file screening and canonical preorder/lexical matching.

use super::types::{WalkRunInput, WalkRunnerScratch};
use crate::direct_match::schema::{
    DirectHitSink, DirectProgram, ExecutionObserver, FileContext, FileScreenFlags, SourceBytes,
};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};

/// Stateless walk runner composing pass execution, matcher, trie dispatch, and evaluator.
pub trait WalkRunnerServicePort {
    /// Single-file `TreeConsumerServicePort` borrowing `&'a Self`, `&'a mut WalkRunnerScratch`,
    /// and `WalkRunInput<'a, O, H>`.
    type Consumer<'a, O: ExecutionObserver + 'a, H: DirectHitSink + 'a>: TreeConsumerServicePort
        + From<(&'a Self, &'a mut WalkRunnerScratch, WalkRunInput<'a, O, H>)>
    where
        Self: 'a;

    /// Single-file `TreeWalkServicePort` borrowing `&'a Self`, `&'a mut WalkRunnerScratch`,
    /// one live tree, and `WalkRunInput<'a, O, H>`.
    type Walk<'a, T: SyntaxTreeServicePort + 'a, O: ExecutionObserver + 'a, H: DirectHitSink + 'a>: TreeWalkServicePort
        + From<(
            &'a Self,
            &'a mut WalkRunnerScratch,
            &'a T,
            WalkRunInput<'a, O, H>,
        )>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker walk-runner scratch buffers.
    fn new_scratch(&self) -> WalkRunnerScratch;

    /// Screen one file before parsing and report whether any clause may match.
    fn screen_file(
        &self,
        scratch: &mut WalkRunnerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag;

    /// Read per-file lexical and flow demand flags after screening.
    fn file_flags(&self, scratch: &WalkRunnerScratch) -> FileScreenFlags;
}
