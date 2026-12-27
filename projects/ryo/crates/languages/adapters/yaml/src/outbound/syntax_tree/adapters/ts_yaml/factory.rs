//! Factory constructing the flat-preorder `ts_yaml` outbound adapter.

use super::adapter::SyntaxTreeTsYamlAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable flat-preorder YAML 1.2 `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeTsYamlAdapter::new(instruments)
}
