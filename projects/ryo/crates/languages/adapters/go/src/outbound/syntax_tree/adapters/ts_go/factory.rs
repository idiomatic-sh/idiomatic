//! Bind the pure-Rust flat preorder Go syntax-tree adapter behind `SyntaxTreeOutboundPort`.

use super::adapter::SyntaxTreeTsGoAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct the pure-Rust flat preorder Go syntax-tree adapter.
#[must_use = "constructs the pure-Rust flat preorder Go syntax-tree adapter"]
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeTsGoAdapter::new(instruments)
}
