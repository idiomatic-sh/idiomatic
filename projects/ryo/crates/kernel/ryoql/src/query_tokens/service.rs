//! Lexical token reader for structural RyoQL.
use super::interface::QueryTokensServicePort;
use super::schema::{CursorStep, QueryCursor};
use super::types::{BareWord, ByteOffset, GrammarFault};
use instrumentation::{Instruments, PointName};
use ryo_relations::cells::types::Integer;

/// Lexical token service with injected instruments.
pub(super) struct QueryTokensService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> QueryTokensService<I> {
    /// Bind the token reader to the caller's instruments.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Read one bare identifier/keyword token from the cursor.
    fn read_word<'i>(cursor: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let rest: &'i str = (*cursor).into();
        let bytes = rest.as_bytes();
        let end = bytes
            .iter()
            .position(|&byte| !(byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'))
            .unwrap_or(bytes.len());
        if end == 0 {
            return Err(GrammarFault::Backtrack);
        }
        let slice = rest.get(..end).ok_or(GrammarFault::Cut)?;
        *cursor = QueryCursor::try_from(CursorStep {
            cursor: *cursor,
            amount: ByteOffset::from(end),
        })?;
        Ok(BareWord(slice))
    }

    /// Read one double-quoted string literal token from the cursor.
    fn read_quoted<'i>(cursor: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        let rest: &'i str = (*cursor).into();
        let Some(inner) = rest.strip_prefix('"') else {
            return Err(GrammarFault::Backtrack);
        };
        let Some(close) = inner.find('"') else {
            return Err(GrammarFault::Cut);
        };
        let slice = inner.get(..close).ok_or(GrammarFault::Cut)?;
        *cursor = QueryCursor::try_from(CursorStep {
            cursor: *cursor,
            amount: ByteOffset::from(close + 2),
        })?;
        Ok(BareWord(slice))
    }

    /// Read one signed decimal integer literal from the cursor.
    fn read_number(cursor: &mut QueryCursor<'_>) -> Result<Integer, GrammarFault> {
        let rest: &str = (*cursor).into();
        let bytes = rest.as_bytes();
        let start = usize::from(bytes.first() == Some(&b'-'));
        let tail = match bytes.get(start..) {
            Some(slice) => slice,
            None => &[],
        };
        let digits = tail.iter().take_while(|byte| byte.is_ascii_digit()).count();
        if digits == 0 {
            return Err(GrammarFault::Backtrack);
        }
        let len = start + digits;
        let num_str = rest.get(..len).ok_or(GrammarFault::Cut)?;
        let Ok(parsed) = num_str.parse::<i64>() else {
            return Err(GrammarFault::Cut);
        };
        *cursor = QueryCursor::try_from(CursorStep {
            cursor: *cursor,
            amount: ByteOffset::from(len),
        })?;
        Ok(Integer::from(parsed))
    }
}

impl<'i, I: Instruments> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>
    for QueryTokensService<I>
{
    fn number(&self, input: &mut QueryCursor<'i>) -> Result<Integer, GrammarFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || Self::read_number(input))
    }

    fn name_or_string(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                Self::read_quoted(input).or_else(|_| Self::read_word(input))
            })
    }

    fn quoted(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || Self::read_quoted(input))
    }

    fn word(&self, input: &mut QueryCursor<'i>) -> Result<BareWord<'i>, GrammarFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || Self::read_word(input))
    }
}

impl<'i> From<&'i str> for QueryCursor<'i> {
    fn from(original: &'i str) -> Self {
        Self {
            original: original.into(),
            position: 0.into(),
        }
    }
}

impl<'i> From<QueryCursor<'i>> for &'i str {
    fn from(cursor: QueryCursor<'i>) -> Self {
        let raw: &'i str = cursor.original.into();
        let pos: usize = cursor.position.into();
        let Some(slice) = raw.get(pos..) else {
            return match raw.get(raw.len()..) {
                Some(empty) => empty,
                None => raw,
            };
        };
        slice
    }
}

impl From<QueryCursor<'_>> for ByteOffset {
    fn from(cursor: QueryCursor<'_>) -> Self {
        cursor.position
    }
}
