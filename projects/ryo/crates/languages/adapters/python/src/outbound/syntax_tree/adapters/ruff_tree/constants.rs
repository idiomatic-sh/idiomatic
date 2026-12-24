//! Fixed constants for the zero-copy `ruff_python_parser` tree adapter.

/// Single-byte replacement used to keep byte offsets invariant on invalid UTF-8 bytes.
pub(super) const UNREADABLE_BYTE: char = '\x01';

/// Extension identifying Python type stub files (`.pyi`).
pub(super) const STUB_EXTENSION: &str = ".pyi";
