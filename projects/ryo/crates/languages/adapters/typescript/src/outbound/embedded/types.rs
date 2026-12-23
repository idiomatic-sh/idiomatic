//! The types of the `embedded` port: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::author::types::{ByteSlice, ValidatedSource};

/// The text of a file that carries typescript among other text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Markup<'a>(pub &'a str);

/// Whether embedded blocks can be addressed in the original byte range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HostMarkup<'a> {
    /// The full host is UTF-8.
    Complete(Markup<'a>),
    /// Only a prefix could be decoded.
    Truncated,
}

/// Accept only complete UTF-8 hosts so extracted spans always refer to the original bytes.
impl<'a> From<ByteSlice<'a>> for HostMarkup<'a> {
    fn from(source: ByteSlice<'a>) -> Self {
        let checked = ValidatedSource::from(source);
        let prefix = <&str>::from(&checked);
        if prefix.len() == <&[u8]>::from(source).len() {
            HostMarkup::Complete(Markup(prefix))
        } else {
            HostMarkup::Truncated
        }
    }
}
