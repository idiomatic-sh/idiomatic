//! Exercise the production walk and catalog dispatch for a Go relation.

use crate::fixtures::contracts::walk_with;
use crate::inbound::use_cases::walk::fixtures::{FillSummary, Reader};
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{CatalogMembership, RelationsItem};
use ryo_replay::RecordingKit;

/// Build the production reader with separately measured worker and storage.
pub(crate) fn new(
    worker: RecordingKit,
    storage: RecordingKit,
) -> Reader<impl WalkProviderServicePort<Instruments = RecordingKit>> {
    Reader::new(walk_with(worker), storage)
}

/// Decode a completed answer in the same traversal order as the typed reference.
pub(crate) fn reading<R>(
    summary: &FillSummary,
    path: &str,
    source: &str,
) -> Vec<Vec<super::decode::Cell>>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let rows = super::decode::decode_columns(
        &summary.sink.columns,
        R::kinds(),
        &summary.lookup,
        source.as_bytes(),
        path,
        summary.unknowns,
    );
    super::decode::remap_nodes(rows, &summary.positions)
}
