//! A provider cannot add a caller-supplied collaborator to the walk operation.

use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{WalkError, WalkRequest};

struct Unbound<Tree>(Tree);

impl<Tree:ryo_language::TreeRead> WalkUseCase for Unbound<Tree> {
    fn walk(
        &mut self,
        _: WalkRequest<'_>,
        _: &mut Tree,
    ) -> Result<(), WalkError> {
        Ok(())
    }
}

fn main() {}
