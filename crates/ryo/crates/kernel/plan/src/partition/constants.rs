//! Column names and measurement counters owned by rule partitioning.

use instrumentation::{CountName, count_literal};
use ryo_table::{NameText, table::service::name_literal};

/// Canonical relation name of the file inventory relation (`filesystem.file`).
pub(crate) const FILE_INVENTORY_NAME: &str = "filesystem.file";
/// Output column written by a `file` emit subject eligible for per-file slicing.
pub(crate) const FILE_SUBJECT: NameText<'static> = name_literal(b"file");
/// Parent column name on a native child-edge base relation.
pub(crate) const PARENT_COLUMN: NameText<'static> = name_literal(b"parent");
/// Child column name on a native child-edge base relation.
pub(crate) const CHILD_COLUMN: NameText<'static> = name_literal(b"child");
/// Node identity column name on tree-backed axis inputs.
pub(crate) const ID_COLUMN: NameText<'static> = name_literal(b"id");
/// Measurement counter for input steps partitioned.
pub(crate) const PARTITION_ROWS_IN: CountName = count_literal(b"rows_in");
/// Measurement counter for crossing relations produced.
pub(crate) const PARTITION_ROWS_OUT: CountName = count_literal(b"rows_out");
