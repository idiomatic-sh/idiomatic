//! Gate parsing by file path before opening a native tree session.

use super::concepts::file_walker::interface::FileWalkerServicePort;
use super::interface::DirectWalkServicePort;
use super::schema::{FileSelection, WalkAction};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::{NameText, SyntaxAcceptance};

/// Pre-parse file admission clock.
enum DirectWalkPoint {
    /// Path selection before opening the parser.
    Select,
}

impl From<DirectWalkPoint> for PointName {
    fn from(point: DirectWalkPoint) -> Self {
        match point {
            DirectWalkPoint::Select => module_path!().into(),
        }
    }
}

/// Reusable worker holding a parser provider, its storage, and one file walker.
pub(super) struct DirectWalkService<P: SyntaxTreeProviderServicePort, W, I> {
    /// Caller-selected parser provider.
    provider: P,
    /// Reusable worker-local parser storage.
    storage: P::Storage,
    /// Bound per-file walker and visitor.
    walker: W,
    /// Selection recorder (DIP: `Recording` or `Noop`).
    instruments: I,
}

impl<P: SyntaxTreeProviderServicePort, W, I: Instruments> DirectWalkService<P, W, I> {
    /// Allocate worker parser storage once and bind dependencies.
    pub(super) fn new(provider: P, walker: W, instruments: I) -> Self {
        let storage = provider.storage();
        Self {
            provider,
            storage,
            walker,
            instruments,
        }
    }
}

impl<P: SyntaxTreeProviderServicePort, W: FileWalkerServicePort, I: Instruments>
    DirectWalkServicePort for DirectWalkService<P, W, I>
{
    fn enter_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError> {
        let started = self.instruments.enter(DirectWalkPoint::Select.into());
        let decision = self.walker.select_directory(directory);
        self.instruments.leave(started, &[]);
        decision
    }

    fn walk_file(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let started = self.instruments.enter(DirectWalkPoint::Select.into());
        let selection = self.walker.select_file(file);
        self.instruments.leave(started, &[]);
        let result = match selection {
            Ok(FileSelection::Skip) => Ok(SyntaxAcceptance::Undetermined),
            Ok(FileSelection::Parse(demand, flow)) => {
                P::Session::from((&self.provider, &mut self.walker, &mut self.storage))
                    .open_tree(file, source, demand, flow)
            }
            Err(error) => Err(error),
        };
        self.walker.finish_unreported();
        result
    }
}
