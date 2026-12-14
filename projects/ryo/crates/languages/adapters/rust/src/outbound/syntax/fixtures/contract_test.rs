//! The `syntax` port's contract holds an adapter to account: one that makes no elements fails it.

use super::check;
use crate::domain::syntax::types::ParserScratch;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{Instruments, WalkError, WalkRequest};

/// An adapter that makes nothing of any source.
struct Nothing;

impl<I: Instruments> SyntaxOutboundPort<I> for Nothing {
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = Nothing;
}

impl<I>
    From<(
        &Nothing,
        &mut ryo_language::FileTreeWriter<'_, I>,
        &mut ParserScratch,
    )> for Nothing
{
    fn from(
        _: (
            &Nothing,
            &mut ryo_language::FileTreeWriter<'_, I>,
            &mut ParserScratch,
        ),
    ) -> Self {
        Self
    }
}

impl SyntaxReadServicePort for Nothing {
    fn read(&mut self, _request: &WalkRequest<'_>) -> Result<(), WalkError> {
        Ok(())
    }
}

#[test]
#[should_panic(expected = "a_function_gives_its_elements_in_order")]
fn an_adapter_that_makes_nothing_breaks_the_contract() {
    check(|_| Nothing);
}
