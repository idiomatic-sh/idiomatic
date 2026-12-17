//! A provider cannot add a caller-supplied collaborator to the walk operation.
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::interface::WalkUseCase;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;

struct Unbound<Tree>(Tree);

impl<Tree: TreeRead> WalkUseCase for Unbound<Tree> {
    fn walk(&mut self, _: WalkRequest<'_>, _: &mut Tree) -> Result<(), WalkError> {
        Ok(())
    }
}

fn main() {}
