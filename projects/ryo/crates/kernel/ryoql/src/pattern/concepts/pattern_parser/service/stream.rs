//! Cursor advancement and token consumption methods on `ParseStream`.

use super::super::types::ParseStream;
use crate::pattern::constants::Terminal;
use crate::pattern::schema::Punctuation;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, QueryView, WordText};
use ryo_relations::cells::types::Integer;

impl<'i, T> ParseStream<'_, 'i, T> {
    /// Current absolute byte offset of the cursor.
    pub(super) const fn offset(&self) -> ByteOffset {
        self.cursor.position
    }

    /// Advance past ASCII whitespace and return the remaining query slice.
    pub(super) fn trim_space(&mut self) -> QueryView<'i> {
        let text: &'i str = self.cursor.original.into();
        let pos: usize = self.cursor.position.into();
        let rest = text.split_at(pos).1.trim_start();
        self.cursor.position = (text.len() - rest.len()).into();
        rest.into()
    }

    /// Advance past leading ASCII whitespace.
    pub(super) fn skip_space(&mut self) {
        let text: &'i str = self.cursor.original.into();
        let pos: usize = self.cursor.position.into();
        let rest = text.split_at(pos).1.trim_start();
        self.cursor.position = (text.len() - rest.len()).into();
    }

    /// Verify that only ASCII whitespace remains at the end of the source.
    pub(super) fn consume_end(&mut self) -> Result<(), ByteOffset> {
        if <&str>::from(self.trim_space()).is_empty() {
            Ok(())
        } else {
            Err(self.cursor.position)
        }
    }

    /// Consume one expected punctuation character after skipping whitespace.
    pub(super) fn consume_mark(&mut self, mark: Punctuation) -> Result<(), ByteOffset> {
        let rest = <&str>::from(self.trim_space());
        if !rest.starts_with(mark.0) {
            return Err(self.cursor.position);
        }
        self.cursor.position = (usize::from(self.cursor.position) + mark.0.len_utf8()).into();
        Ok(())
    }

    /// Consume the longest matching operator terminal from `table`.
    pub(super) fn consume_operator(
        &mut self,
        table: &'static [Terminal],
    ) -> Result<Terminal, ByteOffset> {
        let rest = <&str>::from(self.trim_space());
        let found = table
            .iter()
            .copied()
            .find(|tok| rest.starts_with(tok.0))
            .ok_or(self.cursor.position)?;
        self.cursor.position = (usize::from(self.cursor.position) + found.0.len()).into();
        Ok(found)
    }
}

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Match a whole reserved word without consuming an identifier prefix.
    pub(super) fn consume_keyword(&mut self, expected: Terminal) -> Result<(), ByteOffset> {
        self.skip_space();
        let rest: &str = self.cursor.into();
        if !rest.starts_with(expected.0) {
            return Err(self.cursor.position);
        }
        let mut probe = self.cursor;
        let Ok(word) = self.tokens.word(&mut probe) else {
            return Err(self.cursor.position);
        };
        if word.0 != expected.0 {
            return Err(self.cursor.position);
        }
        self.cursor = probe;
        Ok(())
    }

    /// Consume one bare identifier or quoted string literal.
    pub(super) fn consume_name(&mut self) -> Result<WordText, ByteOffset> {
        self.skip_space();
        match self.tokens.name_or_string(&mut self.cursor) {
            Ok(word) => Ok(WordText(word.0.into())),
            Err(..) => Err(self.cursor.position),
        }
    }

    /// Consume one bare identifier token.
    pub(super) fn consume_word(&mut self) -> Result<WordText, ByteOffset> {
        self.skip_space();
        match self.tokens.word(&mut self.cursor) {
            Ok(word) => Ok(WordText(word.0.into())),
            Err(..) => Err(self.cursor.position),
        }
    }

    /// Consume one signed decimal integer literal.
    pub(super) fn consume_number(&mut self) -> Result<Integer, ByteOffset> {
        self.skip_space();
        match self.tokens.number(&mut self.cursor) {
            Ok(value) => Ok(value),
            Err(..) => Err(self.cursor.position),
        }
    }

    /// Consume one `$name` parameter reference.
    pub(super) fn consume_param(&mut self) -> Result<WordText, ByteOffset> {
        self.consume_mark(Punctuation('$'))?;
        let Ok(word) = self.tokens.word(&mut self.cursor) else {
            return Err(self.cursor.position);
        };
        Ok(WordText(word.0.into()))
    }
}
