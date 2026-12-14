//! Bind the reader's provider and scratch to the output tree and visitor for this file.

use super::interface::{WalkProviderServicePort, WalkUseCase};
use crate::connection::concepts::file_visit::interface::FileVisit;
use ryo_tree::FileTreeWriter;

/// Borrow the existing provider and buffers without copying file data or allocating.
///
/// The bound operation drops before the reader resets scratch or reuses the visitor.
#[must_use = "run the bound walk on the file request"]
pub fn new<'a, 'tree, W, V>(
    provider: &'a W,
    tree: &'a mut FileTreeWriter<'tree, W::Instruments>,
    scratch: &'a mut W::Scratch,
    visit: &'a mut V,
) -> impl WalkUseCase + 'a
where
    'tree: 'a,
    W: WalkProviderServicePort,
    V: FileVisit<Instruments = W::Instruments>,
{
    W::UseCase::from((provider, tree, scratch, visit))
}
