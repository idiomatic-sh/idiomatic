//! A provider cannot add a caller-supplied collaborator to the walk operation.

use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{WalkError, WalkRequest};

struct Unbound;

impl WalkUseCase for Unbound {
    fn walk(
        &mut self,
        _: WalkRequest<'_>,
        _: &mut ryo_language::FileTreeWriter<'_, instrumentation::Off>,
    ) -> Result<(), WalkError> {
        Ok(())
    }
}

fn main() {}
