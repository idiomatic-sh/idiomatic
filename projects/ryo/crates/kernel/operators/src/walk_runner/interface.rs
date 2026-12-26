//! Service port for single-file screening and preorder matching over a live syntax tree.

use super::types::WalkRunInput;
use crate::direct_match::schema::{
    DirectHit, DirectProgram, FileContext, FileScreenFlags, SourceBytes,
};
use ryo_language::{Flag, Offset};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};

/// Per-file `TreeConsumerServicePort` handle returned by `WalkRunnerServicePort::Consumer`.
pub trait WalkRunnerConsumerServicePort: TreeConsumerServicePort {}

/// Synthetic single-root `SyntaxTreeServicePort` handle returned by `WalkRunnerServicePort::RawTree`.
pub trait WalkRunnerRawTreeServicePort: SyntaxTreeServicePort<Node = ()> {}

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

    /// Synthetic single-root `SyntaxTreeServicePort` for syntax-independent `run_rejected` execution.
    type RawTree<'a>: WalkRunnerRawTreeServicePort + From<(&'a Self, Offset)>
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

    /// Borrow lexed tokens captured from a lexical-only rejected file, if any.
    fn rejected_tokens(&self) -> &[SyntaxToken];

    /// Execute syntax-independent `File` / `Line` clauses directly on raw source bytes
    /// when syntax parsing rejected the file.
    ///
    /// # Errors
    /// Propagates matcher or evaluator failures.
    fn run_rejected(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Result<Vec<DirectHit>, WalkError>;
}
