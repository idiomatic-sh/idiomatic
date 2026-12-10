//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

/// The bytes of a TOML file, borrowed: what the port reads into a tree. TOML is UTF-8; bytes that are not are part of the file
/// the parser could not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxSource<'a>(pub &'a [u8]);

/// Whether the syntax adapter should decode scalar values in addition to quoted keys and strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodeRequest {
    /// Decode quoted keys and strings only (when no relation asks for scalar values).
    KeysOnly,
    /// Decode quoted keys, strings, and unquoted scalar values (booleans, integers, floats, datetimes).
    ScalarsAndKeys,
}
