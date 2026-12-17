//! TOML storage retained for one reader.
use crate::domain::file_view::types::WorkerScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
/// Borrow the buffers that are cleared after each walk.
pub(crate) trait BuffersServicePort<P = ()>: WalkScratchServicePort {
    /// Access this reader's own parser and line offsets.
    fn state(&mut self) -> &mut WorkerScratch<P>;
}
