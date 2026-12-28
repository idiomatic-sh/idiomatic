//! Static constants for the `swc_html_tree` adapter.

/// Optional leading UTF-8 BOM character stripped before passing source to `swc_html_parser`.
pub(super) const BOM: char = '\u{feff}';

/// Initial stack capacity for iterative preorder DOM traversal.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Initial child buffer capacity for iterative preorder DOM traversal.
pub(super) const CHILD_VEC_INIT_CAP: usize = 16_usize;

/// Maximum recorded token capacity retained in worker-local storage across files.
pub(super) const RETAIN_TOKEN_CAP: usize = 4_096_usize;

/// Source byte threshold above which `hstr` thread-local atom GC runs after dropping a DOM.
pub(super) const ATOM_GC_THRESHOLD_BYTES: usize = 65_536_usize;

/// Decimal radix reported for numeric HTML attribute values.
pub(super) const DECIMAL_RADIX: i64 = 10_i64;

/// HTML ASCII whitespace characters defined by the WHATWG Infra Standard.
pub(super) const HTML_WHITESPACE: [char; 5] = ['\t', '\n', '\u{0c}', '\r', ' '];
