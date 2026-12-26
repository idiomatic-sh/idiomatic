//! Constants, regex/glob fragments, and screening literals for the pack compiler.

pub(super) const USED_TAG: u16 = 1 << 0;
pub(super) const USED_TEXT: u16 = 1 << 1;
pub(super) const USED_OP: u16 = 1 << 2;
pub(super) const USED_PARENT: u16 = 1 << 3;
pub(super) const USED_FIRST_BYTE: u16 = 1 << 4;
pub(super) const USED_CHILD_KIND: u16 = 1 << 5;
pub(super) const USED_STATIC_NAME: u16 = 1 << 6;
pub(super) const USED_QUALIFIED_NAME: u16 = 1 << 7;
pub(super) const USED_BINDING_STATE: u16 = 1 << 8;
pub(super) const USED_BINDING_ACCESS: u16 = 1 << 9;
pub(super) const USED_BINDING_KIND: u16 = 1 << 10;

pub(super) const PROVEN_STATIC_NAME: u8 = 1 << 0;
pub(super) const PROVEN_QUALIFIED_NAME: u8 = 1 << 1;
pub(super) const PROVEN_BINDING_STATE: u8 = 1 << 2;
pub(super) const PROVEN_BINDING_ACCESS: u8 = 1 << 3;
pub(super) const PROVEN_BINDING_KIND: u8 = 1 << 4;

pub(super) const MAX_FIELD_DEPTH: u8 = 3;
pub(super) const WILDCARD_KIND_THRESHOLD: usize = 32;

pub(super) const KF_ACTIVE: u8 = 2;
pub(super) const KF_CACHE_TOKS: u8 = 4;

pub(super) const KIND_MASK_BITS: usize = 1024;
pub(super) const ASCII_LIMIT: u8 = 128;
pub(super) const WORD_SHIFT: u8 = 6;
pub(super) const WORD_MASK: u8 = 63;
pub(super) const CHUNK_SIZE: usize = 64;
pub(super) const MAX_NEEDLES: usize = 3;
pub(super) const MAX_LITERAL_GROUPS: usize = 2;
pub(super) const HIGH_FANOUT_LIMIT: usize = 12;
pub(super) const ARENA_INIT_CAP: usize = 256;
pub(super) const VM_INIT_CAP: usize = 16;

pub(super) const GLOB_STAR_STAR_SLASH: &str = "(?:.*/)?";
pub(super) const GLOB_STAR_STAR: &str = ".*";
pub(super) const GLOB_STAR: &str = "[^/]*";
pub(super) const GLOB_QMARK: &str = "[^/]";
pub(super) const GLOB_GROUP_OPEN: &str = "(?:";
pub(super) const GLOB_ALT_SEP: &str = "|";
pub(super) const GLOB_ALT_CLOSE: &str = ")";

pub(super) const GROUP_LIST: &str = "list";
pub(super) const GROUP_NAME: &str = "name";
pub(super) const GROUP_AUDIT: &str = "audit";
pub(super) const GROUP_SAME: &str = "same";
pub(super) const GROUP_NEXT: &str = "next";
pub(super) const GROUP_PREV: &str = "prev";
pub(super) const GROUP_LINES: &str = "lines";
pub(super) const GROUP_FILE: &str = "file";
pub(super) const GROUP_FILE_ANY: &str = "file_any";
pub(super) const GROUP_DISABLE: &str = "disable";
pub(super) const GROUP_DISABLE_SPAN: &str = "disable_span";
pub(super) const GROUP_DISABLE_FLAT: &str = "disable_flat";
pub(super) const GROUP_ENABLE: &str = "enable";
pub(super) const GROUP_SPAN: &str = "span";

pub(super) const BACKSLASH_BYTES: &[u8] = b"\\";
pub(super) const ESCAPE_PREFIX: &[u8] = b"\\u";
pub(super) const NON_ASCII_MARKER: &[u8] = b"";
pub(super) const TARGET_STRING: &[u8] = b"string";
pub(super) const TARGET_TEMPLATE: &[u8] = b"template";
pub(super) const QUAL_SEP: &[u8] = b"::";
pub(super) const QUAL_DEFAULT: &[u8] = b"default";
