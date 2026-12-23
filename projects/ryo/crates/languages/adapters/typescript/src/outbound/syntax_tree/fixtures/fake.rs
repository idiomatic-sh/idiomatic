//! A deterministic syntax tree adapter for consumer tests.
use ryo_language::walk::concepts::{
    syntax_tree_provider::interface::{
        SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
    },
    tree_consumer::interface::TreeConsumerServicePort,
};
use ryo_language::{NameText, TokenDemand};

use super::super::interface::{Source, SyntaxTreeOutboundPort, Text};
use ryo_language::connection::errors::WalkError;

pub(crate) struct SyntaxTreeFake;
impl SyntaxTreeOutboundPort for SyntaxTreeFake {
    type Provider<'a> = FailedParser;
    fn text<'a>(&self, source: Source<'a>) -> Result<Text<'a>, WalkError> {
        str::from_utf8(source).map_err(|_error| WalkError::Rejected)
    }
}
#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Inject a native parser failure after successful UTF-8 admission.
pub(crate) struct FailedParser;
impl From<&SyntaxTreeFake> for FailedParser {
    fn from(_: &SyntaxTreeFake) -> Self {
        Self
    }
}
impl SyntaxTreeProviderServicePort for FailedParser {
    type Storage = usize;
    fn storage(&self) -> usize {
        0
    }
    type Session<'a, C: TreeConsumerServicePort + 'a> = Failure<'a>;
}
pub(crate) struct Failure<'a>(&'a mut usize);
impl<'a, C> From<(&'a FailedParser, &'a mut C, &'a mut usize)> for Failure<'a> {
    fn from((_, _, attempts): (&'a FailedParser, &'a mut C, &'a mut usize)) -> Self {
        Self(attempts)
    }
}
impl SyntaxTreeSessionServicePort for Failure<'_> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: &[u8],
        _tokens: TokenDemand,
    ) -> Result<(), WalkError> {
        let _text = SyntaxTreeFake.text(source)?;
        *self.0 += 1;
        Err(WalkError::Library)
    }
}
