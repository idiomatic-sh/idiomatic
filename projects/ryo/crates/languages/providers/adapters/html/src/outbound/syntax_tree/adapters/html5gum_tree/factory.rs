//! Construct the flat-arena `html5gum` syntax-tree adapter.

use super::adapter::{
    HtmlTreeService, HtmlTreeSession, HtmlTreeSessionService, SyntaxTreeHtml5gumTreeAdapter,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable `SyntaxTreeOutboundPort` backed by `html5gum`.
pub(crate) const fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeHtml5gumTreeAdapter::new(instruments)
}

impl<I, C> HtmlTreeSession<I> for HtmlTreeSessionService<'_, I, C>
where
    I: Instruments,
{
    type Tree<'a>
        = HtmlTreeService<'a, I>
    where
        Self: 'a,
        I: 'a;
}
