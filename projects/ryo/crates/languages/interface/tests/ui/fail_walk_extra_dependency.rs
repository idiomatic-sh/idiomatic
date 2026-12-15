//! A provider cannot add a caller-supplied collaborator to the walk operation.
use ryo_language::{TreeRead, WalkError, WalkRequest};
use ryo_language::walk::interface::WalkUseCase;

struct Unbound<Tree>(Tree);

impl<Tree:TreeRead> WalkUseCase for Unbound<Tree> {
    fn walk(
        &mut self,
        _: WalkRequest<'_>,
        _: &mut Tree,
    ) -> Result<(), WalkError> {
        Ok(())
    }
}

fn main() {}
