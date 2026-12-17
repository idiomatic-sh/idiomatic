//! Token spellings supplied by the syntax reader.
use ryo_table::table::types::NameText;
/// One slot is retained for each syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenWordSpelling<'a> {
    /// Element has no spelling.
    Omitted,
    /// Borrowed source text.
    Text(NameText<'a>),
}
