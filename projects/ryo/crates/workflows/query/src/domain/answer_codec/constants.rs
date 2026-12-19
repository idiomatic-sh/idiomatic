//! Discriminant tags, digest widths, and domain-separation labels for cached answer framing.

/// Five-byte framed payload header identifying the current answer codec layout (v3 adds consulted dependencies).
pub(crate) const CODEC_HEADER: [u8; 5] = *b"RYQA\x03";

/// Byte width of a truncated cache key matching `KeptKey`.
pub(crate) const DIGEST_KEY_BYTES: usize = 16_usize;

/// Byte width of a full 256-bit content digest.
pub(crate) const CONTENT_DIGEST_BYTES: usize = 32_usize;

/// Domain-separation label prefixed into file key hashes.
pub(crate) const FILE_KEY_DOMAIN: &[u8] = b"file-key";

/// Domain-separation label prefixed into scope key hashes (v2 includes row-keeping and unclaimed policies).
pub(crate) const SCOPE_KEY_DOMAIN: &[u8] = b"scope-key-v2";

/// Domain-separation label embedded into in-session admission keys.
pub(crate) const ADMISSION_KEY_DOMAIN: &[u8] = b"admission-key";

/// Discriminant tags for [`ryo_language::author::types::ObservedEntryState`].
pub(crate) const TAG_OBSERVED_FILE: u8 = 0_u8;
/// Discriminant tag for [`ryo_language::author::types::ObservedEntryState::Directory`].
pub(crate) const TAG_OBSERVED_DIRECTORY: u8 = 1_u8;
/// Discriminant tag for [`ryo_language::author::types::ObservedEntryState::Other`].
pub(crate) const TAG_OBSERVED_OTHER: u8 = 2_u8;
/// Discriminant tag for [`ryo_language::author::types::ObservedEntryState::Missing`].
pub(crate) const TAG_OBSERVED_MISSING: u8 = 3_u8;
/// Discriminant tag for [`ryo_language::author::types::ObservedEntryState::Unknown`].
pub(crate) const TAG_OBSERVED_UNKNOWN: u8 = 4_u8;

/// Discriminant tag for [`ryo_language::author::types::ProjectDependencyState::Missing`].
pub(crate) const TAG_DEP_MISSING: u8 = 0_u8;
/// Discriminant tag for [`ryo_language::author::types::ProjectDependencyState::Present`].
pub(crate) const TAG_DEP_PRESENT: u8 = 1_u8;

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

/// Discriminant tag for [`ryo_tree::locate::types::Place::Missing`].
pub(crate) const TAG_PLACE_MISSING: u8 = 0_u8;
/// Discriminant tag for [`ryo_tree::locate::types::Place::At`].
pub(crate) const TAG_PLACE_AT: u8 = 1_u8;

/// Discriminant tag for [`crate::domain::decode::types::SkipReason::SyntaxError`].
pub(crate) const TAG_SKIP_SYNTAX: u8 = 0_u8;
/// Discriminant tag for [`crate::domain::decode::types::SkipReason::UnclaimedLanguage`].
pub(crate) const TAG_SKIP_UNCLAIMED: u8 = 1_u8;
/// Discriminant tag for [`crate::domain::decode::types::SkipReason::ExcludedByGlob`].
pub(crate) const TAG_SKIP_EXCLUDED: u8 = 2_u8;
/// Discriminant tag for [`crate::domain::decode::types::SkipReason::Other`].
pub(crate) const TAG_SKIP_OTHER: u8 = 3_u8;

/// Standard SHA-256 initial hash state words.
pub(crate) const SHA256_INIT: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// Standard SHA-256 round constants.
pub(crate) const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Hash project authority, inventory and search inputs.
pub(super) const POINT_PROJECT_DIGEST: &[u8] = b"query.project_digest";
/// Derive the complete request scope key.
pub(super) const POINT_SCOPE_KEY: &[u8] = b"query.scope_key";
