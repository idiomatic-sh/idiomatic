//! Wire format version tags and digest widths for cached answer framing.

/// Framing version tag written at the head of every encoded scope or file answer payload.
pub(crate) const FORMAT_VERSION: u8 = 1_u8;

/// Byte width of a truncated BLAKE3 cache key matching `KeptKey`.
pub const DIGEST_KEY_BYTES: usize = 16_usize;

/// Byte width of a full BLAKE3 content digest.
pub const CONTENT_DIGEST_BYTES: usize = 32_usize;

/// Discriminant tag for [`crate::domain::decode::types::Slot::Nothing`].
pub(crate) const TAG_SLOT_NOTHING: u8 = 0_u8;
/// Discriminant tag for [`crate::domain::decode::types::Cell::File`].
pub(crate) const TAG_CELL_FILE: u8 = 1_u8;
/// Discriminant tag for [`crate::domain::decode::types::Cell::Node`].
pub(crate) const TAG_CELL_NODE: u8 = 2_u8;
/// Discriminant tag for [`crate::domain::decode::types::Cell::Span`].
pub(crate) const TAG_CELL_SPAN: u8 = 3_u8;
/// Discriminant tag for [`crate::domain::decode::types::Cell::Symbol`].
pub(crate) const TAG_CELL_SYMBOL: u8 = 4_u8;
/// Discriminant tag for [`crate::domain::decode::types::Cell::Number`].
pub(crate) const TAG_CELL_NUMBER: u8 = 5_u8;
/// Discriminant tag for [`crate::domain::decode::types::Cell::Flag`].
pub(crate) const TAG_CELL_FLAG: u8 = 6_u8;

/// Discriminant tag for [`ryo_tree::Place::Missing`].
pub(crate) const TAG_PLACE_MISSING: u8 = 0_u8;
/// Discriminant tag for [`ryo_tree::Place::At`].
pub(crate) const TAG_PLACE_AT: u8 = 1_u8;

/// Discriminant tag for [`crate::domain::decode::types::SkipReason::SyntaxError`].
pub(crate) const TAG_SKIP_SYNTAX: u8 = 0_u8;
/// Discriminant tag for [`crate::domain::decode::types::SkipReason::UnclaimedLanguage`].
pub(crate) const TAG_SKIP_UNCLAIMED: u8 = 1_u8;
/// Discriminant tag for [`crate::domain::decode::types::SkipReason::ExcludedByGlob`].
pub(crate) const TAG_SKIP_EXCLUDED: u8 = 2_u8;
/// Discriminant tag for [`crate::domain::decode::types::SkipReason::Other`].
pub(crate) const TAG_SKIP_OTHER: u8 = 3_u8;
