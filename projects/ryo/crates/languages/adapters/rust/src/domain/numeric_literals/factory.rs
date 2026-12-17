//! Bind numeric row extraction for one Rust worker.
use super::interface::NumericLiteralsServicePort;
use super::service::NumericLiteralsService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;

/// Use this worker's traversal, syntax reads, property decoder and cell encoding.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Send + Sync,
    elements: impl ElementReads + Send + Sync,
    cells: impl Cells + Send + Sync,
    decoded: impl Decoded + Send + Sync,
) -> impl NumericLiteralsServicePort + Send + Sync {
    NumericLiteralsService::new(instruments, view, elements, cells, decoded)
}
