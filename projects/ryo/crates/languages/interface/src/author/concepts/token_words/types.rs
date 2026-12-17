//! Token spellings supplied by the syntax reader.
use ryo_table::table::types::NameText;
/// One slot is retained for each syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenSpelling<'a> {
    /// Element has no spelling.
    Omitted,
    /// Borrowed source text.
    Text(NameText<'a>),
}
impl<'a> From<Option<NameText<'a>>> for TokenSpelling<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        value.map_or(Self::Omitted, Self::Text)
    }
}
