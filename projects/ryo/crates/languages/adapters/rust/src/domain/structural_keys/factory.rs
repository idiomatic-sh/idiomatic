//! Bind the structural index and syntax readers for one Rust worker.
use super::interface::StructuralKeysServicePort;
use super::service::StructuralKeysService;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Symbol;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

/// Use the same class policy for preparation and lookups.
pub(crate) fn new(
    instruments: impl Instruments,
    elements: impl ElementReads + Send + Sync,
    decoded: impl Decoded + Send + Sync,
    intern: impl Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol + Send + Sync,
    shapes: impl ShapesServicePort + Send + Sync,
) -> impl StructuralKeysServicePort + Send + Sync {
    StructuralKeysService::new(elements, decoded, intern, shapes, instruments)
}
