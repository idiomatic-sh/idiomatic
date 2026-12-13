//! The `raw_format` concept's interface.

use super::types::RawSegments;
use super::types::{RawFormatBody, RawFormatToken};
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows, SyntaxCompleteness};

/// The `raw_format` concept interface.
pub(crate) trait RawFormat {
    /// Field projection over a lending token stream.
    type Writer<'i, I: ryo_language::Instruments + 'i, S: SegmentStream>: WriteRawFields;
    /// Bind the parser stream and worker for one file.
    fn writer<'i, I, S>(&self, instruments: &'i I, strings: S) -> Self::Writer<'i, I, S>
    where
        I: ryo_language::Instruments,
        S: SegmentStream;
    /// Whether every token of a string was parsed.
    fn segments_whole(&self, parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness;
    /// Whether the file was read whole by its parser and lexer.
    fn source_whole(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
    ) -> SyntaxCompleteness;

    /// Check the ordinary string-token envelope and borrow its raw body unchanged.
    fn body<'a>(&self, token: RawFormatToken<'a>) -> Option<RawFormatBody<'a>>;
}

/// A lending iterator over literals with independently parsed token spellings.
pub(crate) trait SegmentStream {
    /// Borrow the next literal and its answers until the next advance.
    fn next_segments(&mut self) -> Option<RawSegments<'_>>;
}

/// Write a complete raw field request.
pub(crate) trait WriteRawFields {
    /// Group fields by literal and preserve segment order and ordinal.
    fn field_rows(
        &mut self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    );
}
