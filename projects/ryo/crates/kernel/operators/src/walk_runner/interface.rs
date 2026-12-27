//! Service port for single-file screening and canonical preorder matching over a live syntax tree.

use super::types::WalkRunInput;
use crate::direct_match::schema::{DirectProgram, FileContext, FileScreenFlags, SourceBytes};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};

/// Per-file `TreeConsumerServicePort` handle returned by `WalkRunnerServicePort::Consumer`.
pub trait WalkRunnerConsumerServicePort: TreeConsumerServicePort {}

/// Composes screening, preorder pass execution, matching, and post-structural evaluation for one worker.
pub trait WalkRunnerServicePort {
    /// Single-file `TreeConsumerServicePort` borrowing this runner and per-file `WalkRunInput`.
    type Consumer<'a>: WalkRunnerConsumerServicePort + From<(&'a mut Self, WalkRunInput<'a>)>
    where
        Self: 'a;

    /// Single-file `TreeWalkServicePort` borrowing this runner, one live tree, and `WalkRunInput`.
    type Walk<'a, T: SyntaxTreeServicePort + 'a>: TreeWalkServicePort
        + From<(&'a mut Self, &'a T, WalkRunInput<'a>)>
    where
        Self: 'a;

    /// Screen one file before parsing and report whether any clause may match.
    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag;

    /// Read per-file lexical and flow demand flags after screening.
    fn file_flags(&self) -> FileScreenFlags;
}
