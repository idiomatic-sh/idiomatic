//! One identifier and its enclosing syntax.
use ryo_language::CellWord;
/// Encoded values for the language-owned mention columns.
pub(crate) struct RustMention {
    /// Occurrence node.
    pub(crate) occurrence: CellWord,
    /// Lexical owner.
    pub(crate) owner: CellWord,
    /// Referenced name.
    pub(crate) target: CellWord,
    /// Source file.
    pub(crate) file: CellWord,
    /// Lexical range.
    pub(crate) span: CellWord,
}
