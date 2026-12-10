//! Parse preserved logical token spellings without decoding or concatenating bodies.
use super::interface::RawFormat;
use super::types::{RawFormatBody, RawFormatToken};

/// The `raw_format` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawFormatService;

impl RawFormat for RawFormatService {
    fn body<'a>(&self, token: RawFormatToken<'a>) -> Option<RawFormatBody<'a>> {
        let token = token.0;
        let bytes = token.as_bytes();
        let prefix = usize::from(matches!(bytes.first(), Some(b'r' | b'R' | b'u' | b'U')));
        let quoted = token.get(prefix..)?;
        let quote = *quoted.as_bytes().first()?;
        if !matches!(quote, b'\'' | b'"') {
            return None;
        }
        let width = if quoted
            .as_bytes()
            .get(..3)
            .is_some_and(|first| first.iter().all(|byte| *byte == quote))
        {
            3
        } else {
            1
        };
        let end = quoted.len().checked_sub(width)?;
        if end < width
            || !quoted
                .as_bytes()
                .get(end..)?
                .iter()
                .all(|byte| *byte == quote)
        {
            return None;
        }
        quoted.get(width..end).map(RawFormatBody)
    }
}
