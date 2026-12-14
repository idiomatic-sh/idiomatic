//! Bind the structural index and syntax readers for one Rust worker.

use super::interface::RustShapesServicePort;
use ryo_language::{
    ByteSlice, Decoded, ElementReads, Instruments, NameText, ShapesServicePort, Symbol, Symbols,
};

/// Use the same class policy for preparation and lookups.
pub(crate) fn new(
    instruments: impl Instruments,
    elements: impl ElementReads + Send + Sync,
    decoded: impl Decoded + Send + Sync,
    intern: impl Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol + Send + Sync,
    shapes: impl ShapesServicePort + Send + Sync,
) -> impl RustShapesServicePort + Send + Sync {
    super::service::RustShapesService::new(elements, decoded, intern, shapes, instruments)
}
