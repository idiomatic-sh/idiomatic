//! Stateless service port for single-file screening and canonical preorder/lexical matching.

use super::types::{WalkRunInput, WalkRunnerScratch};
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, FileScreenFlags};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};

/// Stateless walk runner composing pass execution, matcher, trie dispatch, and evaluator.
pub trait WalkRunnerServicePort {
    /// Instrumentation kit retained by this runner for per-file consumer/walk timing.
    type Kit: Instruments;

    /// Single-file `TreeConsumerServicePort` borrowing `&'a Self`, `&'a mut WalkRunnerScratch`,
    /// and `WalkRunInput<'a, 'p, F>`.
    type Consumer<'a, 'p: 'a, F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 'a>: TreeConsumerServicePort
        + From<(&'a Self, &'a mut WalkRunnerScratch, WalkRunInput<'a, 'p, F>)>
    where
        Self: 'a;

    /// Single-file `TreeWalkServicePort` borrowing `&'a Self`, `&'a mut WalkRunnerScratch`,
    /// one live tree, and `WalkRunInput<'a, 'p, F>`.
    type Walk<
        'a,
        'p: 'a,
        T: SyntaxTreeServicePort + 'a,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 'a,
    >: TreeWalkServicePort
        + From<(
            &'a Self,
            &'a mut WalkRunnerScratch,
            &'a T,
            WalkRunInput<'a, 'p, F>,
        )>
    where
        Self: 'a;

    /// Single-file rejected-file lexical `TreeWalkServicePort` borrowing `&'a Self`,
    /// `&'a mut WalkRunnerScratch`, one lexical file view, and `WalkRunInput<'a, 'p, F>`.
    type LexicalWalk<
        'a,
        'p: 'a,
        L: LexicalFileServicePort + 'a,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 'a,
    >: TreeWalkServicePort
        + From<(
            &'a Self,
            &'a mut WalkRunnerScratch,
            &'a L,
            WalkRunInput<'a, 'p, F>,
        )>
    where
        Self: 'a;

    /// Borrow the injected instrumentation kit for per-file consumer and walk timing.
    fn runner_kit(&self) -> &Self::Kit;

    /// Allocate fresh reusable per-worker walk-runner scratch buffers.
    fn new_scratch(&self) -> WalkRunnerScratch;

    /// Screen one file before parsing and report whether any clause may match.
    fn screen_file(
        &self,
        scratch: &mut WalkRunnerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: ByteSlice<'_>,
    ) -> Flag;

    /// Read per-file lexical and flow demand flags after screening.
    fn file_flags(&self, scratch: &WalkRunnerScratch) -> FileScreenFlags;
}
