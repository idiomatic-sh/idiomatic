//! A provider cannot add a caller-supplied collaborator to the walk operation.
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;

struct Unbound<Tree>(Tree);

impl<Tree: TreeRead> WalkServicePort for Unbound<Tree> {
    fn walk(&mut self, _: WalkRequest<'_>, _: &mut Tree) -> Result<(), WalkError> {
        Ok(())
    }
}

fn main() {}
