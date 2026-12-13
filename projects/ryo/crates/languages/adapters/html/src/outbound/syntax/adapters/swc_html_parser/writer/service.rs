//! Reconstruct lexical source order from the tokenizer's spans.
use super::super::types::RecordedToken;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use ryo_language::Offset;

/// Writes the source-ordered tokens and any gaps in their coverage.
pub(crate) trait WriteLexical {
    /// Emit the recorded tokens through the end of the source.
    fn lexical(
        &self,
        tokens: &[RecordedToken],
        length: Offset,
        emit: impl FnMut(Kind, Offset, Offset),
    );
}

/// Writes source-ordered token spans with the provider's measuring kit.
#[derive(Debug)]
pub(crate) struct LexicalWriterService<I> {
    /// Kit supplied by the language composition root.
    instruments: I,
}

impl<I: ryo_language::Instruments> LexicalWriterService<I> {
    /// Bind the provider kit.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> WriteLexical for LexicalWriterService<I> {
    /// Writes the compact lexical tokens recorded during parsing and the bytes no token covers as text
    /// the parser could not read.
    fn lexical(
        &self,
        tokens: &[RecordedToken],
        length: Offset,
        mut emit: impl FnMut(Kind, Offset, Offset),
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.lexical)
            )));
        let mut cursor = Offset::from(0_u32);
        for &RecordedToken { kind, from, to } in tokens {
            if cursor < from {
                emit(Kind::Extra(Extra::Error), cursor, from);
            }
            if cursor <= from && from < to {
                emit(Kind::Token(kind), from, to);
            }
            cursor = cursor.max(to);
        }
        if cursor < length {
            emit(Kind::Extra(Extra::Error), cursor, length);
        }
        self.instruments.leave(mark, &[]);
    }
}
