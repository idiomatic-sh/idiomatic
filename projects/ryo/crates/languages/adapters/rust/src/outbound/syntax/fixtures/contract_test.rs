//! The `syntax` port's contract holds an adapter to account: one that makes no elements fails it.

use super::check;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{SourceWords, WalkError};

/// An adapter that makes nothing of any source.
struct Nothing;

impl SyntaxOutboundPort for Nothing {
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn read(&self, _text: SyntaxSource<'_>, _out: &mut impl Output) -> Result<(), WalkError> {
        Ok(())
    }
}

#[test]
#[should_panic(expected = "a_function_gives_its_elements_in_order")]
fn an_adapter_that_makes_nothing_breaks_the_contract() {
    check(|_| Nothing);
}
