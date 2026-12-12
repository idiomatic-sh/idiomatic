//! Wire codes shared with parsers and table queries.
use super::types::{FieldCode, Flags, wrap_field_code, wrap_flags};
use ryo_table::Count;
use ryo_table::table::service::count_from_le_bytes;

/// A field absent from the grammar.
pub const NO_FIELD: FieldCode = wrap_field_code(0);
/// Bit marking a written token.
pub const TOKEN: Flags = wrap_flags(1);
/// Bit marking a grammar-implied node.
pub const IMPLIED: Flags = wrap_flags(2);
/// Initial tree vocabulary budget.
pub const KIND_LIMIT: Count = count_from_le_bytes(1024_usize.to_le_bytes());
/// Neutral representation in the unreachable error arm of the UTF-8 boundary.
pub(super) const EMPTY_CODE: &str = "";
/// Stable identifier for `tree.read.offset_index`.
pub(super) const OFFSET_INDEX: &[u8; 22] = b"tree.read.offset_index";
/// Stable identifier for `tree.numbering.postings`.
pub(super) const POSTINGS: &[u8; 23] = b"tree.numbering.postings";
/// Stable identifier for `tree.write.present`.
pub(super) const PRESENT: &[u8; 18] = b"tree.write.present";
/// Stable identifier for `tree.text.property`.
pub(super) const PROPERTY: &[u8; 18] = b"tree.text.property";
