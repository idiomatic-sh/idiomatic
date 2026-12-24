//! Factory constructing the zero-copy `ra_tree` syntax-tree adapter.

use super::adapter::{RaTreeAdapter, RaTreeSession};
use super::types::RaTreeStorage;
use crate::domain::fields::interface::FieldsServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a zero-shadow-tree `ra_ap_syntax` fact adapter.
pub(crate) fn new<I, F>(instruments: I, fields: F) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
    F: FieldsServicePort + Send + Sync + 'static,
{
    RaTreeAdapter::new(instruments, fields)
}

impl<I, F> SyntaxTreeOutboundPort for RaTreeAdapter<I, F>
where
    I: Instruments,
    F: FieldsServicePort + Send + Sync + 'static,
{
    type Storage = RaTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RaTreeSession<'a, I, F, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.allocate_storage()
    }
}
