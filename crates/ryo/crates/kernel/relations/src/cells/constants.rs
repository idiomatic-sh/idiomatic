//! Reserved locations and id ranges.
use super::types::{wrap_file_id, wrap_place_number, wrap_worker_number};
use crate::cells::types::{FileId, PlaceNumber, WorkerNumber};

/// The missing file identifier.
pub const NO_FILE: FileId = wrap_file_id(u32::MAX);
/// First diagnostic ordinal.
pub const DIAGNOSTIC_BASE: ryo_tree::ChildOrdinal =
    ryo_tree::tree_read::service::child_ordinal_from_le_bytes(0x8000_0000_u32.to_le_bytes());
/// Project worker that owns derived names.
pub const CROSS_FILE: WorkerNumber = wrap_worker_number(u32::MAX);
/// High bit of the place of a derived name.
pub const CROSS_PLACE: PlaceNumber = wrap_place_number(1 << 31);

// The per-cell representation is part of the measured reference contract.
const _: () = assert!(
    size_of::<super::types::Value>() == 16,
    "a relation cell occupies sixteen bytes"
);
