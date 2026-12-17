//! Bind the reader's provider and scratch to the output tree and visitor for this file.
use super::interface::{WalkProviderServicePort, WalkUseCase};
use crate::connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Borrow the existing provider and buffers without copying file data or allocating.
///
/// The bound operation drops before the reader resets scratch or reuses the visitor.
#[must_use = "run the bound walk on the file request"]
pub fn new<'a, W, Tree, V>(
    provider: &'a W,
    tree: &'a mut Tree,
    scratch: &'a mut W::Scratch,
    visit: &'a mut V,
) -> impl WalkUseCase + 'a
where
    W: WalkProviderServicePort,
    Tree: TreeReadServicePort,
    V: ParsedVisitServicePort<W>,
{
    W::UseCase::from((provider, tree, scratch, visit))
}
