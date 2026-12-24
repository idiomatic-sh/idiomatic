//! Factory constructing the zero-copy `ruff_tree` syntax-tree adapter.

use super::adapter::{RuffTreeAdapter, RuffTreeSession};
use super::types::RuffTreeStorage;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a zero-shadow-tree `ruff_python_parser` fact adapter.
pub(crate) fn new<I, F, G>(
    settings: Settings,
    instruments: I,
    fields: F,
    nodes: G,
) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
    F: NodeFieldsServicePort + Send + Sync + 'static,
    G: NodeIndexServicePort + Send + Sync + 'static,
{
    RuffTreeAdapter::new(settings, instruments, fields, nodes)
}

impl<I, F, G> SyntaxTreeOutboundPort for RuffTreeAdapter<I, F, G>
where
    I: Instruments,
    F: NodeFieldsServicePort + Send + Sync + 'static,
    G: NodeIndexServicePort + Send + Sync + 'static,
{
    type Storage = RuffTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RuffTreeSession<'a, I, F, G, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.allocate_storage()
    }
}
