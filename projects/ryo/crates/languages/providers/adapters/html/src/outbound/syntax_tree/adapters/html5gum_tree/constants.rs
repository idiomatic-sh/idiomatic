//! Static constants for the `html5gum_tree` flat-arena HTML5 adapter.

/// Optional leading UTF-8 BOM character stripped before tokenizing.
pub(super) const BOM: char = '\u{feff}';

/// Initial stack capacity for iterative preorder DOM traversal.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Initial child buffer capacity for iterative preorder DOM traversal.
pub(super) const CHILD_VEC_INIT_CAP: usize = 16_usize;

/// Maximum recorded node count retained in worker-local storage across files.
pub(super) const RETAIN_NODE_CAP: usize = 4_096_usize;

/// Maximum decoded text slab bytes retained in worker-local storage across files.
pub(super) const RETAIN_SLAB_BYTES: usize = 32_768_usize;

/// Maximum recorded token capacity retained in worker-local storage across files.
pub(super) const RETAIN_TOKEN_CAP: usize = 4_096_usize;

/// Maximum parse diagnostics retained in worker-local storage across files.
pub(super) const RETAIN_DIAG_CAP: usize = 256_usize;

/// Decimal radix reported for numeric HTML attribute values.
pub(super) const DECIMAL_RADIX: i64 = 10_i64;

/// HTML ASCII whitespace characters defined by the WHATWG Infra Standard.
pub(super) const HTML_WHITESPACE: [char; 5] = ['\t', '\n', '\u{0c}', '\r', ' '];
