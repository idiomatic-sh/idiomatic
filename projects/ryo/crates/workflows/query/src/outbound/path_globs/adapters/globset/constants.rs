//! Glob syntax character sets for the `globset` path-globs adapter.

/// Characters that prevent a glob from being treated as an exact literal path.
pub(super) const GLOB_META_CHARS: [char; 7] = ['*', '?', '[', ']', '{', '}', '\\'];

/// Characters that disallow fixed-prefix extraction.
pub(super) const PREFIX_DISALLOWED_CHARS: [char; 3] = ['{', '}', '\\'];

/// Characters that terminate a fixed literal prefix.
pub(super) const PREFIX_STOP_CHARS: [char; 3] = ['*', '?', '['];

/// Canonical path separator trimmed from extracted directory prefixes.
pub(super) const PATH_SEPARATOR: char = '/';
