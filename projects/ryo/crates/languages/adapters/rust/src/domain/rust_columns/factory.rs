//! Bind the tree lookup chosen at the provider edge.
use super::interface::RustColumnsServicePort;
use super::service::RustColumnsService;
use crate::domain::syntax::types::LiteralDecoder;
use ryo_language::{Instruments, TreeLookupServicePort};

/// Bind the selected column lookup, literal decoder and recorder.
pub(crate) fn new(
    instruments: impl Instruments,
    lookup: impl TreeLookupServicePort,
    decode: LiteralDecoder,
) -> impl RustColumnsServicePort + Clone + Send + Sync + 'static {
    RustColumnsService::new(instruments, lookup, decode)
}
